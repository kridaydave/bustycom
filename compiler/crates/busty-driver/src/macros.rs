//! Proc-macro expansion, over the host process.
//!
//! The expansion phase's second engine. `macro_rules!` is in-process (and not
//! built); a proc macro is a dylib the compiler does not link, and this module is
//! what turns one into items: it resolves a derive to the crate that declares it,
//! asks `busty-macro-host` to expand it, and parses the tokens that come back.
//!
//! **The transport is a process**, and the choice is priced in
//! `docs/proc-macro-hosting.md`. The host is spawned lazily — a crate with no
//! derive spawns nothing — and every expansion costs one line on a pipe. A panic
//! inside the macro, or a dylib the loader refuses, ends the *host*: the compiler
//! reports a coded refusal naming the macro and its crate and keeps going.
//!
//! Every failure here is a [`busty_diag::Diagnostic`] with a code:
//!
//! - `BUSTY004` (`Code::MACRO_FAILED`) when the macro itself failed — it panicked,
//!   emitted an error, produced tokens that are not items, or the host died;
//! - `BUSTY002` (`Code::UNSUPPORTED`) when this build does not implement what was
//!   asked — a `proc_macro` API the host refuses, a file that is not a proc-macro
//!   crate, a derive that no loaded crate declares, or the wrong macro kind.

use std::path::PathBuf;

use busty_diag::{Code, Diags};
use busty_macro_host::process::{HostProcess, Request};
use busty_macro_host::{ErrorCode, MacroError, MacroInfo, MacroKind};
use busty_span::Span;
use busty_syntax::Derive;

use crate::cli::Invocation;

/// A derive resolved to the crate and macro that declare it.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub krate: String,
    pub dylib: PathBuf,
    pub macro_name: String,
}

/// A proc-macro crate the compiler knows about: what `--extern` named, where its
/// dylib is, and the macros the host read out of it.
struct CrateInfo {
    /// The crate's own name, read out of the dylib by the host.
    name: String,
    /// The `--extern` name or path stem when it disagrees with `name`:
    /// `--extern other=libbar.so` renames the crate, and rustc resolves both the
    /// extern name a build wrote and the crate's own name.
    extern_name: Option<String>,
    path: PathBuf,
    macros: Vec<MacroInfo>,
}

impl CrateInfo {
    fn answers_to(&self, name: &str) -> bool {
        self.name == name || self.extern_name.as_deref() == Some(name)
    }

    /// Every name a qualified path may use for this crate.
    fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.extern_name.as_deref())
    }
}

/// The proc-macro crates one compilation links, and where each lives. Resolution
/// is over this alone, which is what its tests exercise.
#[derive(Default)]
pub struct Registry {
    crates: Vec<CrateInfo>,
}

/// The host process and the crates it registered for this compilation.
pub struct ProcMacros {
    host: HostProcess,
    registry: Registry,
}

impl ProcMacros {
    /// Open the host and register every proc-macro `--extern`. `None` when the
    /// compilation has none, and `None` after a diagnostic when the host or a
    /// dylib cannot be used: a build that cannot expand a derive must stop, not
    /// compile around it.
    pub fn open(inv: &Invocation, diags: &mut Diags) -> Option<ProcMacros> {
        let externs: Vec<(String, PathBuf)> = inv
            .externs
            .iter()
            .filter(|extern_crate| extern_crate.is_proc_macro())
            .map(|extern_crate| (extern_crate.name.clone(), extern_crate.path.clone()))
            .collect();
        if externs.is_empty() {
            return None;
        }
        let binary = match host_binary() {
            Ok(binary) => binary,
            Err(message) => {
                diags.error(Code::UNSUPPORTED, Span::DUMMY, message);
                return None;
            }
        };
        let mut host = match HostProcess::spawn(&binary) {
            Ok(host) => host,
            Err(error) => {
                report(diags, &error, Span::DUMMY);
                return None;
            }
        };
        let mut crates = Vec::new();
        let mut failed = false;
        for (name, path) in externs {
            match host.request(&Request::list(&path)) {
                Ok(response) if response.ok => {
                    let krate = response.crate_name.unwrap_or_else(|| name.clone());
                    let macros = response
                        .macros
                        .iter()
                        .map(|(name, kind)| MacroInfo { name: name.clone(), kind: *kind, helper_attributes: Vec::new() })
                        .collect();
                    let extern_name = (krate != name).then_some(name);
                    crates.push(CrateInfo { name: krate, extern_name, path, macros });
                }
                Ok(response) => {
                    let error = response.error.unwrap_or_else(|| {
                        MacroError::new(ErrorCode::Load, "the host refused the crate without a reason")
                    });
                    let error = MacroError { krate: error.krate.or(Some(name.clone())), ..error };
                    report(diags, &error, Span::DUMMY);
                    failed = true;
                }
                Err(error) => {
                    report(diags, &error, Span::DUMMY);
                    failed = true;
                }
            }
        }
        if failed {
            return None;
        }
        Some(ProcMacros { host, registry: Registry { crates } })
    }

    /// Which crate declares this derive.
    pub fn resolve(&self, derive: &Derive) -> Result<Resolved, MacroError> {
        self.registry.resolve(derive)
    }

    /// Expand one derive over the item's token text.
    ///
    /// A refusal the *transport* makes (a flooded pipe, a dead host) cannot name
    /// the macro it was running, so the names are attached here: every diagnostic
    /// from expansion names the macro and its crate, whoever noticed the failure.
    pub fn expand(&mut self, resolved: &Resolved, input: &str) -> Result<String, MacroError> {
        self.host.expand_derive(&resolved.dylib, &resolved.macro_name, input).map_err(|error| MacroError {
            krate: error.krate.or_else(|| Some(resolved.krate.clone())),
            macro_name: error.macro_name.or_else(|| Some(resolved.macro_name.clone())),
            ..error
        })
    }
}

impl Registry {
    /// Which crate declares this derive.
    ///
    /// A qualified path (`hello_derive::Greeting`) names its crate. A bare name is
    /// searched across every loaded crate, and two declarations of one name are
    /// refused rather than picked between: rustc resolves that through the extern
    /// prelude and an import, which this build does not have, so a guess would be
    /// a wrong expansion rather than a refusal.
    pub fn resolve(&self, derive: &Derive) -> Result<Resolved, MacroError> {
        if let Some(qualifier) = &derive.qualifier {
            let Some(krate) = self.crates.iter().find(|krate| krate.answers_to(qualifier)) else {
                let known: Vec<&str> = self.crates.iter().flat_map(CrateInfo::names).collect();
                return Err(MacroError::new(
                    ErrorCode::NoSuchMacro,
                    format!(
                        "names crate `{qualifier}`, which is not a proc-macro crate this compilation links (known: {})",
                        if known.is_empty() { "none".to_owned() } else { known.join(", ") }
                    ),
                )
                .for_macro(derive.name.clone()));
            };
            return self.find_in(krate, &derive.name);
        }
        let mut matches: Vec<&CrateInfo> = self
            .crates
            .iter()
            .filter(|krate| krate.macros.iter().any(|m| m.name == derive.name))
            .collect();
        match matches.len() {
            // The kind is checked by `find_in`, so an attribute macro named like a
            // derive is a wrong-kind refusal rather than "no such macro".
            1 => self.find_in(matches[0], &derive.name),
            0 => {
                let known: Vec<String> = self
                    .crates
                    .iter()
                    .flat_map(|krate| krate.macros.iter().map(|m| format!("{}::{}", krate.name, m.name)))
                    .collect();
                Err(MacroError::new(
                    ErrorCode::NoSuchMacro,
                    format!(
                        "is not declared by any proc-macro crate this compilation links (declared: {})",
                        if known.is_empty() { "none".to_owned() } else { known.join(", ") }
                    ),
                )
                .for_macro(derive.name.clone()))
            }
            _ => {
                matches.sort_by(|a, b| a.name.cmp(&b.name));
                let names: Vec<&str> = matches.iter().map(|krate| krate.name.as_str()).collect();
                Err(MacroError::new(
                    ErrorCode::Ambiguous,
                    format!("is declared by more than one crate ({}); qualify it as `crate::{}`", names.join(", "), derive.name),
                )
                .for_macro(derive.name.clone()))
            }
        }
    }

    fn find_in(&self, krate: &CrateInfo, name: &str) -> Result<Resolved, MacroError> {
        let Some(found) = krate.macros.iter().find(|m| m.name == name) else {
            return Err(MacroError::new(ErrorCode::NoSuchMacro, format!("declares no macro named `{name}`"))
                .in_crate(krate.name.clone())
                .for_macro(name));
        };
        if found.kind != MacroKind::Derive {
            return Err(MacroError::new(
                ErrorCode::WrongKind,
                format!("declares `{name}` as {} macro, not a derive", found.kind.described()),
            )
            .in_crate(krate.name.clone())
            .for_macro(name));
        }
        Ok(Resolved { krate: krate.name.clone(), dylib: krate.path.clone(), macro_name: name.to_owned() })
    }
}

/// Where the host binary is. `BUSTY_MACRO_HOST` first (an explicit path is an
/// explicit decision), then beside the compiler and one directory above it — the
/// workspace's `target/<profile>/` and a `deps/` test binary both resolve that
/// way. A missing host is a coded refusal, never a silent in-process fallback:
/// the two transports have different failure properties and a build must not
/// change which one it is using because a file moved.
pub fn host_binary() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("BUSTY_MACRO_HOST") {
        return Ok(PathBuf::from(path));
    }
    let exe = std::env::current_exe()
        .map_err(|e| format!("could not find the compiler's own path to look for the proc-macro host: {e}"))?;
    let mut tried = Vec::new();
    for dir in exe.ancestors().skip(1).take(2) {
        let candidate = dir.join("busty-macro-host");
        if candidate.is_file() {
            return Ok(candidate);
        }
        tried.push(candidate);
    }
    Err(format!(
        "the proc-macro host binary `busty-macro-host` is not where the compiler looked ({}); build this workspace's binaries together, or set `BUSTY_MACRO_HOST` to the host",
        tried.iter().map(|path| path.display().to_string()).collect::<Vec<_>>().join(", ")
    ))
}

/// Turn a host refusal into a coded diagnostic. `BUSTY004` is the macro itself
/// failing; `BUSTY002` is this build not implementing what the macro asked for.
pub fn report(diags: &mut Diags, error: &MacroError, span: Span) {
    let code = match error.code {
        // The macro itself failed, or the host running it was lost because the
        // macro flooded the pipe its answers share.
        ErrorCode::Panicked | ErrorCode::MacroDiagnostic | ErrorCode::HostExited | ErrorCode::Flooded => {
            Code::MACRO_FAILED
        }
        _ => Code::UNSUPPORTED,
    };
    diags.error(code, span, error.sentence());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crate_info(name: &str, macros: &[(&str, MacroKind)]) -> CrateInfo {
        crate_info_as(name, None, macros)
    }

    /// One crate whose `--extern` name differs from the name inside its dylib.
    fn crate_info_as(name: &str, extern_name: Option<&str>, macros: &[(&str, MacroKind)]) -> CrateInfo {
        CrateInfo {
            name: name.to_owned(),
            extern_name: extern_name.map(str::to_owned),
            path: PathBuf::from(format!("/tmp/lib{name}.so")),
            macros: macros
                .iter()
                .map(|(name, kind)| MacroInfo { name: (*name).to_owned(), kind: *kind, helper_attributes: Vec::new() })
                .collect(),
        }
    }

    fn derive(path: &str) -> Derive {
        let segments: Vec<String> = path.split("::").map(str::to_owned).collect();
        Derive {
            path: path.to_owned(),
            name: segments.last().cloned().unwrap(),
            qualifier: if segments.len() > 1 { segments.first().cloned() } else { None },
            span: Span::DUMMY,
        }
    }

    fn lookup(crates: Vec<CrateInfo>, path: &str) -> Result<Resolved, MacroError> {
        Registry { crates }.resolve(&derive(path))
    }

    #[test]
    fn a_bare_name_resolves_to_the_one_crate_that_declares_it() {
        let crates = vec![
            crate_info("alpha", &[("Greeting", MacroKind::Derive)]),
            crate_info("beta", &[("Other", MacroKind::Derive)]),
        ];
        let resolved = lookup(crates, "Greeting").expect("resolves");
        assert_eq!(resolved.krate, "alpha");
        assert_eq!(resolved.dylib, PathBuf::from("/tmp/libalpha.so"));
    }

    #[test]
    fn a_qualified_name_resolves_through_its_crate() {
        let crates = vec![
            crate_info("alpha", &[("Greeting", MacroKind::Derive)]),
            crate_info("beta", &[("Greeting", MacroKind::Derive)]),
        ];
        let resolved = lookup(crates, "beta::Greeting").expect("resolves");
        assert_eq!(resolved.krate, "beta");
    }

    #[test]
    fn two_declarations_of_one_name_are_refused_not_picked_between() {
        let crates = vec![
            crate_info("alpha", &[("Greeting", MacroKind::Derive)]),
            crate_info("beta", &[("Greeting", MacroKind::Derive)]),
        ];
        let error = lookup(crates, "Greeting").expect_err("ambiguous");
        assert_eq!(error.code, ErrorCode::Ambiguous);
        assert!(error.message.contains("alpha, beta"), "{}", error.message);
    }

    #[test]
    fn an_unknown_name_names_what_is_available() {
        let crates = vec![crate_info("alpha", &[("Greeting", MacroKind::Derive)])];
        let error = lookup(crates, "Nope").expect_err("unknown");
        assert_eq!(error.code, ErrorCode::NoSuchMacro);
        assert!(error.message.contains("alpha::Greeting"), "{}", error.message);
    }

    #[test]
    fn a_renamed_extern_resolves_by_the_name_the_build_wrote_and_by_its_own() {
        // `--extern other=libbar.so` is how rustc addresses a renamed dependency:
        // both `other::Greeting` and `bar::Greeting` name the same crate, and one
        // crate answering to two names is not an ambiguity.
        let renamed_crate = || vec![crate_info_as("bar", Some("other"), &[("Greeting", MacroKind::Derive)])];
        let renamed = lookup(renamed_crate(), "other::Greeting").expect("the extern name resolves");
        assert_eq!(renamed.krate, "bar");
        assert_eq!(renamed.dylib, PathBuf::from("/tmp/libbar.so"));
        let own = lookup(renamed_crate(), "bar::Greeting").expect("the crate's own name resolves");
        assert_eq!(own.krate, "bar");
        let bare = lookup(renamed_crate(), "Greeting").expect("a bare name is not ambiguous");
        assert_eq!(bare.krate, "bar");
    }

    #[test]
    fn an_unknown_qualifier_lists_both_names_a_crate_answers_to() {
        let crates = vec![crate_info_as("bar", Some("other"), &[("Greeting", MacroKind::Derive)])];
        let error = lookup(crates, "nope::Greeting").expect_err("unknown crate");
        assert_eq!(error.code, ErrorCode::NoSuchMacro);
        assert!(error.message.contains("bar, other"), "{}", error.message);
    }

    #[test]
    fn an_attribute_macro_is_not_a_derive() {
        let crates = vec![crate_info("alpha", &[("around", MacroKind::Attribute)])];
        let error = lookup(crates, "around").expect_err("wrong kind");
        assert_eq!(error.code, ErrorCode::WrongKind);
    }
}
