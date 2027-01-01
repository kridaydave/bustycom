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
    /// The name a path addresses this crate by. `--extern other=libbar.so` renames
    /// the crate: rustc keeps only the extern name in scope, so the dylib's own
    /// name is not a path that resolves, and accepting it would expand a macro the
    /// build never wrote.
    fn addressed_as(&self) -> &str {
        self.extern_name.as_deref().unwrap_or(&self.name)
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
        Self::open_with(inv, &[], diags)
    }

    /// The same, with the proc-macro crates this compilation did not receive as
    /// an `--extern`: a derive a dependency re-exported (`clap::Parser` is
    /// `clap_derive::Parser`), opened from the dylib its image names beside it.
    pub fn open_with(inv: &Invocation, reexported: &[(String, PathBuf)], diags: &mut Diags) -> Option<ProcMacros> {
        let mut externs = proc_macro_externs(inv);
        for (krate, path) in reexported {
            if !externs.iter().any(|(name, _)| name == krate) {
                externs.push((krate.clone(), path.clone()));
            }
        }
        if externs.is_empty() {
            return None;
        }
        let (host, registry) = load(externs, diags)?;
        Some(ProcMacros { host, registry })
    }

    /// Which crate declares this derive.
    pub fn resolve(&self, derive: &Derive) -> Result<Resolved, MacroError> {
        self.registry.resolve(derive)
    }

    /// The helper attributes the derive's dylib declares:
    /// `#[proc_macro_derive(Parser, attributes(command, arg, …))]`.
    pub fn helper_attributes(&self, derive: &Derive) -> Vec<String> {
        self.registry.helper_attributes(derive)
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
    /// The crates a path can address, each with the names it declares.
    fn declared(&self) -> Vec<(String, Vec<String>)> {
        self.crates
            .iter()
            .map(|krate| {
                (krate.addressed_as().to_owned(), krate.macros.iter().map(|m| m.name.clone()).collect())
            })
            .collect()
    }
}

fn proc_macro_externs(inv: &Invocation) -> Vec<(String, PathBuf)> {
    inv.externs
        .iter()
        .filter(|extern_crate| extern_crate.is_proc_macro())
        .map(|extern_crate| (extern_crate.name.clone(), extern_crate.path.clone()))
        .collect()
}

/// List every proc-macro `--extern` through the host, for both expansion and
/// resolution. `None` after a diagnostic when the host or a dylib cannot be used.
fn load(externs: Vec<(String, PathBuf)>, diags: &mut Diags) -> Option<(HostProcess, Registry)> {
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
                    .map(|(name, kind)| MacroInfo {
                        name: name.clone(),
                        kind: *kind,
                        helper_attributes: response
                            .macro_helpers
                            .iter()
                            .find(|(known, _)| known == name)
                            .map(|(_, helpers)| helpers.clone())
                            .unwrap_or_default(),
                    })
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
    Some((host, Registry { crates }))
}

/// The proc-macro `--extern` crates this compilation links, each with the macro
/// names its dylib declares. Resolution puts each name in the extern prelude, so a
/// crate can `use dep::{self, Derive};` the way it can for any other dependency.
pub fn declarations(inv: &Invocation, diags: &mut Diags) -> Option<Vec<(String, Vec<String>)>> {
    let externs = proc_macro_externs(inv);
    if externs.is_empty() {
        return Some(Vec::new());
    }
    let (_, registry) = load(externs, diags)?;
    Some(registry.declared())
}

impl Registry {
    fn helper_attributes(&self, derive: &Derive) -> Vec<String> {
        let Ok(resolved) = self.resolve(derive) else { return Vec::new() };
        self.crates
            .iter()
            .find(|krate| krate.path == resolved.dylib)
            .and_then(|krate| krate.macros.iter().find(|info| info.name == resolved.macro_name))
            .map(|info| info.helper_attributes.clone())
            .unwrap_or_default()
    }

    /// Which crate declares this derive.
    ///
    /// A qualified path (`hello_derive::Greeting`) names its crate. A bare name is
    /// searched across every loaded crate, and two declarations of one name are
    /// refused rather than picked between: rustc resolves that through the extern
    /// prelude and an import, which this build does not have, so a guess would be
    /// a wrong expansion rather than a refusal.
    ///
    /// The subset is `name` or `crate::name`, and nothing else is guessed at. A
    /// path through a module (`hello_derive::nope::Greeting`) is refused whole: the
    /// first and last segments are not a crate and a name, and expanding the name
    /// anyway expands a macro the source did not name.
    pub fn resolve(&self, derive: &Derive) -> Result<Resolved, MacroError> {
        let qualifier = match derive.qualifier.as_slice() {
            [] => return self.resolve_bare(derive),
            [qualifier] => qualifier,
            _ => {
                return Err(MacroError::new(
                    ErrorCode::NoSuchMacro,
                    format!(
                        "writes `{}`, and this build resolves a derive only as `name` or `crate::name`: a path through a module of a proc-macro crate is refused rather than truncated to its last segment",
                        derive.path
                    ),
                )
                .for_macro(derive.name.clone()))
            }
        };
        if let Some(krate) = self.crates.iter().find(|krate| krate.addressed_as() == qualifier) {
            return self.find_in(krate, &derive.name);
        }
        if let Some(krate) = self.crates.iter().find(|krate| &krate.name == qualifier) {
            return Err(MacroError::new(
                ErrorCode::NoSuchMacro,
                format!(
                    "names crate `{qualifier}` by its own name, but this build links it as `{}`: rustc addresses a renamed crate only by the name the extern wrote",
                    krate.addressed_as()
                ),
            )
            .for_macro(derive.name.clone()));
        }
        let known: Vec<&str> = self.crates.iter().map(CrateInfo::addressed_as).collect();
        Err(MacroError::new(
            ErrorCode::NoSuchMacro,
            format!(
                "names crate `{qualifier}`, which is not a proc-macro crate this compilation links (known: {})",
                if known.is_empty() { "none".to_owned() } else { known.join(", ") }
            ),
        )
        .for_macro(derive.name.clone()))
    }

    fn resolve_bare(&self, derive: &Derive) -> Result<Resolved, MacroError> {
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
                    .flat_map(|krate| krate.macros.iter().map(move |m| format!("{}::{}", krate.addressed_as(), m.name)))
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
                let names: Vec<&str> = matches.iter().map(|krate| krate.addressed_as()).collect();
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
        let (name, qualifier) = segments.split_last().expect("a derive path has a name");
        Derive {
            path: path.to_owned(),
            name: name.clone(),
            qualifier: qualifier.to_vec(),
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
    fn a_renamed_extern_resolves_by_the_name_the_build_wrote() {
        // `--extern other=libbar.so` is how rustc addresses a renamed dependency:
        // the extern prelude holds `other`, and a path through it resolves.
        let renamed_crate = || vec![crate_info_as("bar", Some("other"), &[("Greeting", MacroKind::Derive)])];
        let renamed = lookup(renamed_crate(), "other::Greeting").expect("the extern name resolves");
        assert_eq!(renamed.krate, "bar");
        assert_eq!(renamed.dylib, PathBuf::from("/tmp/libbar.so"));
        let bare = lookup(renamed_crate(), "Greeting").expect("a bare name is not ambiguous");
        assert_eq!(bare.krate, "bar");
    }

    #[test]
    fn a_renamed_crates_own_name_is_refused_because_rustc_does_not_have_it() {
        // With `--extern other=libbar.so`, rustc has no crate named `bar` in scope:
        // `bar::Greeting` is E0433 there, so expanding it here would accept a
        // program the real compiler refuses.
        let crates = vec![crate_info_as("bar", Some("other"), &[("Greeting", MacroKind::Derive)])];
        let error = lookup(crates, "bar::Greeting").expect_err("the own name is not in scope");
        assert_eq!(error.code, ErrorCode::NoSuchMacro);
        assert!(error.message.contains("links it as `other`"), "{}", error.message);
    }

    #[test]
    fn a_path_through_a_module_is_refused_rather_than_truncated() {
        // The repro from review: `#[derive(hello_derive::nope::Greeting)]` expanded
        // `Greeting`, because resolution read the first segment as the crate and
        // the last as the name and dropped the middle. rustc refuses the path.
        let crates = vec![crate_info("hello_derive", &[("Greeting", MacroKind::Derive)])];
        let error = lookup(crates, "hello_derive::nope::Greeting").expect_err("a module path is refused");
        assert_eq!(error.code, ErrorCode::NoSuchMacro);
        assert!(error.message.contains("hello_derive::nope::Greeting"), "{}", error.message);
        assert!(error.message.contains("refused rather than truncated"), "{}", error.message);
    }

    #[test]
    fn an_unknown_qualifier_lists_the_name_that_addresses_each_crate() {
        let crates = vec![crate_info_as("bar", Some("other"), &[("Greeting", MacroKind::Derive)])];
        let error = lookup(crates, "nope::Greeting").expect_err("unknown crate");
        assert_eq!(error.code, ErrorCode::NoSuchMacro);
        assert!(error.message.contains("known: other"), "{}", error.message);
    }

    #[test]
    fn an_attribute_macro_is_not_a_derive() {
        let crates = vec![crate_info("alpha", &[("around", MacroKind::Attribute)])];
        let error = lookup(crates, "around").expect_err("wrong kind");
        assert_eq!(error.code, ErrorCode::WrongKind);
    }
}
