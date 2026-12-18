//! The rustc command-line contract, as much of it as `cargo` uses.
//!
//! Kriday's decision is that busty is a **drop-in `RUSTC`**: `cargo build` with
//! `RUSTC=bustc` must drive it, so the flags cargo passes are the interface, not
//! a convenience. This module is the whole of that surface, and it is small on
//! purpose — an invocation is a few hundred bytes and its resident cost is the
//! argv plus any `@response` file.
//!
//! What cargo actually does, in the order it does it:
//!
//! 1. `bustc -vV` — reads `host:` and `release:` from the last two lines.
//! 2. `bustc - --crate-name ___ --print=file-names ...` — learns the artifact
//!    names it will look for; cargo sends no `-C metadata` or `-C extra-filename`
//!    on this probe, so the names it reads are the ones without a hash.
//! 3. `bustc --crate-name X src/lib.rs --edition=2024 --error-format=json
//!    --json=diagnostic-rendered-ansi,artifacts,future-incompat --crate-type lib
//!    --emit=dep-info,metadata,link -C embed-bitcode=no -C debuginfo=2
//!    -C metadata=<hash> -C extra-filename=-<hash> --out-dir <dir>
//!    -C incremental=<dir> -L dependency=<dir> --extern dep=<path>
//!    --cfg 'feature="std"' --check-cfg <spec>` — compiles one crate.
//!
//! The one flag in that list whose *implementation* is a memory event is
//! `-C incremental`. rustc keeps a dep-graph and a query cache across it; this
//! compiler accepts the flag and ignores it, which is correct and slower (a full
//! recompile per touch). It is never silently dropped: the warning the pipeline
//! emits names it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use busty_diag::{Code, Diags, ErrorFormat};
use busty_span::{Span, FileId};

/// The C sources the runtime objects embedded in this binary were built from,
/// written by `build.rs` and reported by `-vV`.
mod runtime_provenance {
    include!(concat!(env!("OUT_DIR"), "/runtime_provenance.rs"));
}

/// What the crate being compiled is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrateType {
    Bin,
    Lib,
    Rlib,
    Dylib,
    CDylib,
    StaticLib,
    ProcMacro,
}

impl CrateType {
    pub fn parse(s: &str) -> Option<CrateType> {
        match s {
            "bin" => Some(CrateType::Bin),
            "lib" => Some(CrateType::Lib),
            "rlib" => Some(CrateType::Rlib),
            "dylib" => Some(CrateType::Dylib),
            "cdylib" => Some(CrateType::CDylib),
            "staticlib" => Some(CrateType::StaticLib),
            "proc-macro" => Some(CrateType::ProcMacro),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edition {
    E2015,
    E2018,
    E2021,
    E2024,
}

impl Edition {
    pub fn parse(s: &str) -> Option<Edition> {
        match s {
            "2015" => Some(Edition::E2015),
            "2018" => Some(Edition::E2018),
            "2021" => Some(Edition::E2021),
            "2024" => Some(Edition::E2024),
            _ => None,
        }
    }
}

/// `--emit`: which artifacts this invocation must produce. Cargo asks for
/// `dep-info,metadata,link` on a build and `dep-info,metadata` on `cargo check`.
///
/// Only the kinds this build writes are represented, so a request for any other
/// kind is refused where it is parsed and cannot reach a phase that would have to
/// remember to notice it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EmitSet {
    pub link: bool,
    pub metadata: bool,
    pub dep_info: bool,
    pub obj: bool,
}

/// A kind this build does not write. `NotProduced` is a kind rustc plans and this
/// compiler does not; `Unknown` is a kind rustc has never had.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EmitProblem {
    NotProduced(String),
    Unknown(String),
}

impl EmitProblem {
    pub fn message(&self) -> String {
        match self {
            EmitProblem::NotProduced(kind) => format!(
                "`--emit={kind}` is an artifact this build does not produce: it writes objects \
(`--emit=obj`), metadata, dep-info and linked binaries. rustc also plans `asm`, `llvm-ir`, \
`llvm-bc`, `mir` and `thin-link-bitcode`, and none of them is written here"
            ),
            EmitProblem::Unknown(kind) => format!(
                "unknown emit kind: `{kind}` — this build produces `obj`, `metadata`, `link` and \
`dep-info`"
            ),
        }
    }
}

impl EmitSet {
    pub fn parse(spec: &str) -> Result<EmitSet, EmitProblem> {
        let mut set = EmitSet::default();
        for kind in spec.split(',') {
            match kind {
                "link" => set.link = true,
                "metadata" => set.metadata = true,
                "dep-info" => set.dep_info = true,
                "obj" => set.obj = true,
                "asm" | "llvm-ir" | "llvm-bc" | "mir" | "thin-link-bitcode" => {
                    return Err(EmitProblem::NotProduced(kind.to_owned()))
                }
                // rustc refuses a spec naming no kind; treating it as "emit the
                // default" would build an artifact nobody asked for.
                "" => return Err(EmitProblem::Unknown(String::new())),
                _ => return Err(EmitProblem::Unknown(kind.to_owned())),
            }
        }
        Ok(set)
    }
}

#[derive(Clone, Debug)]
pub struct Extern {
    pub name: String,
    pub path: PathBuf,
}

impl Extern {
    /// A proc-macro crate is passed as its dylib, not as metadata: rustc loads it
    /// and calls it, and does not read a `.rmeta` for it. This build does the same
    /// (`busty-macro-host` opens the file), so a `.so`/`.dylib`/`.dll` is the one
    /// `--extern` shape it can honour — every other shape needs the metadata reader
    /// this compiler does not have.
    pub fn is_proc_macro(&self) -> bool {
        matches!(
            self.path.extension().and_then(|extension| extension.to_str()),
            Some("so" | "dylib" | "dll")
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanicStrategy {
    Unwind,
    Abort,
}

/// The `-C` options cargo sets, and only those.
#[derive(Clone, Debug)]
pub struct CodegenOpts {
    pub opt_level: u8,
    pub debuginfo: u8,
    pub codegen_units: u32,
    pub debug_assertions: bool,
    pub overflow_checks: bool,
    pub panic: PanicStrategy,
    pub embed_bitcode: bool,
    pub metadata: Option<String>,
    pub extra_filename: String,
    pub linker: Option<String>,
    pub link_args: Vec<String>,
    /// `-L` paths, kind prefix stripped, handed to the linker driver.
    pub link_search: Vec<String>,
    /// `-l` libraries, as given.
    pub libs: Vec<String>,
    /// `-C lto`. Anything but `off` is refused at codegen: whole-crate IR is the
    /// shape this design removes.
    pub lto: String,
    /// Accepted and ignored. Named here so the decision is in the type.
    pub incremental: Option<PathBuf>,
    /// `-C prefer-dynamic`: rustc's preference to link the runtime dynamically
    /// when a dylib of it is available. Cargo passes it, with no value, for every
    /// `--crate-type proc-macro` build. This build links one way — archived crates
    /// and the objects they were built from — so the preference has nothing to
    /// pick between and the artifact is the one a static link gives; with no dylib
    /// available, that is rustc's own fallback for the same flag. Recorded so a
    /// proc-macro crate's argv is read whole, and read by nothing else.
    pub prefer_dynamic: bool,
}

impl Default for CodegenOpts {
    fn default() -> CodegenOpts {
        CodegenOpts {
            opt_level: 0,
            debuginfo: 0,
            codegen_units: 16,
            debug_assertions: true,
            overflow_checks: true,
            panic: PanicStrategy::Unwind,
            embed_bitcode: false,
            metadata: None,
            extra_filename: String::new(),
            linker: None,
            link_args: Vec::new(),
            link_search: Vec::new(),
            libs: Vec::new(),
            lto: "off".to_owned(),
            incremental: None,
            prefer_dynamic: false,
        }
    }
}

/// `--print`. Cargo's second call passes five of these at once (its
/// target-specific probe: `file-names`, `sysroot`, `split-debuginfo`,
/// `crate-name`, `cfg`) and reads the answers positionally, so the order the
/// flags arrive in is the order they are printed in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Print {
    FileNames,
    Cfg,
    /// This build has no sysroot: the line names the compiler's own directory so
    /// cargo's probe parses, and no artifact is ever looked up under it.
    Sysroot,
    /// The three strategies rustc reports; this build writes none of them.
    SplitDebugInfo,
    CrateName,
    /// This compiler's own: the resident bytes of every crate-wide structure the
    /// budget table names. Not a rustc flag; cargo never passes it.
    Memory,
    /// This compiler's own: what the parsed tree costs, counted where it is built
    /// — nodes by class, inline bytes per node, spans and boxes. Not a rustc flag.
    AstCensus,
    /// This compiler's own: which backend `BUSTY_BACKEND` selects, and for the
    /// LLVM backend whether this build assembles in-process or through a child.
    /// A gate that turns the LLVM backend on has to be able to read back which
    /// backend it turned on: `select_backend` maps anything unrecognised to the
    /// native one, so a misspelling is otherwise silent until some case fails
    /// for a reason nobody attributes to the setting. Not a rustc flag.
    Backend,
}

#[derive(Clone, Debug)]
pub struct Invocation {
    pub crate_name: String,
    pub crate_types: Vec<CrateType>,
    pub edition: Edition,
    pub input: Option<PathBuf>,
    pub out_dir: PathBuf,
    pub output: Option<PathBuf>,
    pub emit: EmitSet,
    pub externs: Vec<Extern>,
    pub cfgs: Vec<String>,
    pub codegen: CodegenOpts,
    pub error_format: ErrorFormat,
    pub json_kinds: Vec<String>,
    pub target: String,
    pub cap_lints: Option<String>,
    /// `--test`: build the crate as a test harness instead of as itself. The
    /// driver appends a `main` that runs every `#[test]` it found and turns on
    /// `cfg(test)`, which is what cargo's test build of a lib asks for.
    pub test: bool,
    /// The lint levels this build honours, by rustc's names: the constant folder's
    /// three refusals are lints there, so `-A arithmetic_overflow` has to reach it.
    pub lints: busty_diag::Lints,
    /// The `--cap-lints` cap, applied once the whole command line is read.
    pub lint_cap: Option<busty_diag::LintLevel>,
    pub prints: Vec<Print>,
    pub verbose_version: bool,
    pub version: bool,
    pub help: bool,
}

/// The host triple this compiler builds for. v1 is a host compiler: a `--target`
/// that is not the host is refused by name rather than compiled wrongly.
pub const HOST: &str = match option_env!("BUSTY_HOST") {
    Some(host) => host,
    None => "x86_64-unknown-linux-gnu",
};

/// The rustc release this compiler's syntax and metadata reader track.
pub const RUSTC_COMPAT: &str = "1.99.0";

impl Default for Invocation {
    fn default() -> Invocation {
        Invocation {
            crate_name: "busty_out".to_owned(),
            crate_types: Vec::new(),
            edition: Edition::E2015,
            input: None,
            out_dir: PathBuf::from("."),
            output: None,
            emit: EmitSet { link: true, ..EmitSet::default() },
            externs: Vec::new(),
            cfgs: Vec::new(),
            codegen: CodegenOpts::default(),
            error_format: ErrorFormat::Human,
            json_kinds: Vec::new(),
            target: HOST.to_owned(),
            cap_lints: None,
            test: false,
            lints: busty_diag::Lints::default(),
            lint_cap: None,
            prints: Vec::new(),
            version: false,
            verbose_version: false,
            help: false,
        }
    }
}

impl Invocation {
    /// The artifacts this invocation will write, in rustc's naming rule —
    /// `lib{name}{extra}.rlib`, `lib{name}{extra}.rmeta`, `{name}{extra}` and the
    /// `.d` beside them. Cargo runs this through `--print file-names` before it
    /// compiles anything, so the naming has to match or cargo looks for a file
    /// that was never written.
    pub fn file_names(&self) -> Vec<String> {
        let stem = format!("{}{}", self.crate_name, self.codegen.extra_filename);
        let mut out = Vec::new();
        for crate_type in &self.crate_types {
            match crate_type {
                CrateType::Bin => out.push(stem.clone()),
                CrateType::Lib | CrateType::Rlib => out.push(format!("lib{stem}.rlib")),
                CrateType::Dylib | CrateType::ProcMacro => out.push(format!("lib{stem}.so")),
                CrateType::CDylib => out.push(format!("lib{stem}.so")),
                CrateType::StaticLib => out.push(format!("lib{stem}.a")),
            }
            if self.emit.metadata && !matches!(crate_type, CrateType::Bin) {
                out.push(format!("lib{stem}.rmeta"));
            }
            if self.emit.dep_info {
                out.push(format!("{stem}.d"));
            }
        }
        // One name per crate type, not a set: rustc prints a line for each type
        // it was asked for, and cargo's probe counts them.
        out
    }

    /// `-vV`. Cargo reads `host:` and `release:`; the first line is the version
    /// it prints and the `LLVM version:` line is what `-Zunpretty` users grep.
    ///
    /// The two `runtime:` lines name the C each runtime object *inside this
    /// binary* was built from. This compiler links binaries for its callers, and
    /// cargo decides whether that C is rebuilt by mtime, so a compiler built once
    /// while `std_runtime.c` carried an experiment and then kept past the revert
    /// reports the digest of the mutated text. That is a fact about the binary
    /// nothing else could state: it prints the right value everywhere the runtime
    /// is buggy (BUST-271).
    ///
    /// The `metadata-format:` line names the image the reader accepts, so a bump
    /// of `busty_meta::MAGIC` moves this output and cargo rebuilds every
    /// dependency for itself. Without it a bump is invisible to cargo's
    /// fingerprint: the dependency keeps its older image, the reader refuses it
    /// with "rebuild the dependency", and `cargo build` reports `Finished` with
    /// that image still in place — a remedy nothing takes. The line belongs to
    /// that fingerprint rather than to the first line, which stays in rustc's
    /// shape for every tool that reads it as one.
    pub fn verbose_version(&self) -> String {
        format!(
            "rustc {RUSTC_COMPAT} (busty compiler {version})\n\
             binary: rustc\n\
             commit-hash: busty\n\
             commit-date: 2026-12-06\n\
             runtime: hashmap_runtime.c sha256={hashmap}\n\
             runtime: std_runtime.c sha256={std}\n\
             metadata-format: {metadata}\n\
             host: {HOST}\n\
             release: {RUSTC_COMPAT}\n\
             LLVM version: {llvm}\n",
            version = env!("CARGO_PKG_VERSION"),
            // This compiler links no LLVM: the release it reports is the one of
            // the assembler that lowers its modules, which is the only LLVM in
            // the build.
            llvm = busty_codegen::assembler_llvm_version(),
            hashmap = runtime_provenance::HASHMAP_RUNTIME_SOURCE_SHA256,
            std = runtime_provenance::STD_RUNTIME_SOURCE_SHA256,
            metadata = busty_meta::MAGIC,
        )
    }

    pub fn version_line(&self) -> String {
        format!("rustc {RUSTC_COMPAT} (busty compiler {})", env!("CARGO_PKG_VERSION"))
    }

    /// `--print cfg`: the target's configuration. One line per cfg, the shape
    /// build scripts and `cc` parse.
    /// The three debug-info strategies rustc reports: this build writes none of
    /// them, and says so by offering no strategy but `off`.
    pub fn split_debuginfo_lines() -> [&'static str; 3] {
        ["off", "packed", "unpacked"]
    }

    pub fn cfg_lines(&self) -> Vec<String> {
        // The same table a `#[cfg]` is evaluated against, so `--print cfg` and the
        // compiler's own reading of a predicate cannot describe two builds.
        let mut out = busty_syntax::host_cfg_lines();
        // `-C debug-assertions=off` is the release profile's flag, and rustc answers
        // `cfg!(debug_assertions)` with it *unset*. The table carried the key
        // unconditionally, so a release build folded it true and took the debug arm
        // of the program — the wrong-answer failure `cfg!` exists to avoid, in the
        // one direction a `#[cfg]` had already been living with.
        if !self.codegen.debug_assertions {
            out.retain(|line| line != "debug_assertions");
        }
        // rustc sets this only for a `--crate-type proc-macro` build, and cargo's
        // probe asks for one; a bin build that reported it would tell a build
        // script something rustc would not.
        if self.crate_types.iter().any(|t| matches!(t, CrateType::ProcMacro)) {
            out.push("proc_macro".to_owned());
        }
        // `--test` sets `cfg(test)`, which is what `#[test]` items are gated on: a
        // test build keeps them (the harness collects them), and a library built as
        // a dependency, where `cfg(test)` is false, drops every `#[test]` body.
        if self.test {
            out.push("test".to_owned());
        }
        // `--cfg` adds to what this crate is built with, and rustc echoes it here:
        // a build script that asks the compiler what it was told would otherwise see
        // only the target's own configuration.
        out.extend(self.cfgs.iter().cloned());
        out.sort();
        out.dedup();
        out
    }
}


/// Why the arguments were refused. rustc exits 1 on a bad argument, and so does
/// this: cargo treats any non-zero exit that is not a diagnostic as a broken
/// compiler, so the message has to be a diagnostic.
#[derive(Debug)]
pub struct UsageError {
    pub message: String,
    pub diags: Diags,
}

fn usage(message: impl Into<String>) -> UsageError {
    let message = message.into();
    let mut diags = Diags::new();
    diags.error(Code::UNSUPPORTED, Span::new(FileId::DUMMY, 0, 0), message.clone());
    UsageError { message, diags }
}

/// Expand `@file` response arguments, which `cargo` does not use but build
/// systems that call `rustc` for link steps do.
fn expand(args: Vec<OsString>) -> Result<Vec<OsString>, UsageError> {
    let mut out = Vec::with_capacity(args.len());
    for arg in args {
        let text = arg.to_string_lossy().into_owned();
        if let Some(path) = text.strip_prefix('@') {
            let body = std::fs::read_to_string(path)
                .map_err(|e| usage(format!("couldn't read response file {path}: {e}")))?;
            out.extend(body.split_whitespace().map(OsString::from));
        } else {
            out.push(arg);
        }
    }
    Ok(out)
}

/// The parser. One pass, no prompts: the crew's unattended contract applies to
/// the compiler too, so an unknown flag is a diagnostic and an exit, never a
/// question.
pub fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Result<Invocation, UsageError> {
    let args = expand(args.into_iter().collect())?;
    let mut inv = Invocation::default();
    let mut iter = args.into_iter().peekable();
    let mut saw_emit = false;

    while let Some(raw) = iter.next() {
        let arg = raw.to_string_lossy().into_owned();
        if arg.starts_with("-C") && arg.len() > 2 {
            apply_codegen(&mut inv, &arg[2..])?;
            continue;
        }
        if arg.starts_with("-Z") && arg.len() > 2 {
            return Err(usage("unstable options (`-Z`) are not implemented".to_owned()));
        }
        // A lint level glued to its value (`-Wwarnings`, which cargo's probe
        // passes); the separate form is handled with the other flags below. The
        // three lints this build's constant folder stands in for are set by name;
        // any other name is accepted and has nothing to apply to.
        if arg.len() > 2 && arg.starts_with('-') && matches!(arg.as_bytes()[1], b'A' | b'W' | b'D' | b'F') {
            let level = match arg.as_bytes()[1] {
                b'A' => busty_diag::LintLevel::Allow,
                b'W' => busty_diag::LintLevel::Warn,
                b'F' => busty_diag::LintLevel::Forbid,
                _ => busty_diag::LintLevel::Deny,
            };
            // The glued form carries its lint name (`-Wwarnings`, which cargo's
            // probe passes): a name this build does not emit has nothing to apply
            // to, and the three it does are set.
            let _ = inv.lints.set(&arg[2..], level);
            continue;
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with('-') => (flag.to_owned(), Some(value.to_owned())),
            _ => (arg.clone(), None),
        };
        let mut value = |name: &str| -> Result<String, UsageError> {
            match inline.clone() {
                Some(v) => Ok(v),
                None => iter
                    .next()
                    .map(|v| v.to_string_lossy().into_owned())
                    .ok_or_else(|| usage(format!("argument to {name} is missing"))),
            }
        };
        match flag.as_str() {
            "--test" => inv.test = true,
            "-h" | "--help" => inv.help = true,
            "-V" | "--version" => inv.version = true,
            "-vV" => inv.verbose_version = true,
            "--crate-name" => inv.crate_name = value("--crate-name")?,
            "--crate-type" => {
                for kind in value("--crate-type")?.split(',') {
                    let parsed = CrateType::parse(kind)
                        .ok_or_else(|| usage(format!("unknown crate type: `{kind}`")))?;
                    inv.crate_types.push(parsed);
                }
            }
            "--edition" => {
                let v = value("--edition")?;
                inv.edition = Edition::parse(&v)
                    .ok_or_else(|| usage(format!("unknown edition: `{v}`")))?;
            }
            "--emit" => {
                saw_emit = true;
                let v = value("--emit")?;
                inv.emit = EmitSet::parse(&v)
                    .map_err(|problem| usage(problem.message()))?;
            }
            "--out-dir" => inv.out_dir = PathBuf::from(value("--out-dir")?),
            "-o" => inv.output = Some(PathBuf::from(value("-o")?)),
            "--error-format" => {
                let v = value("--error-format")?;
                inv.error_format = ErrorFormat::parse(&v)
                    .ok_or_else(|| usage(format!("unknown error format: `{v}`")))?;
            }
            "--json" => {
                inv.json_kinds = value("--json")?.split(',').map(str::to_owned).collect();
                // `--json` is how cargo asks for machine-readable output; the
                // format itself is `--error-format=json`, which cargo also passes.
                if inv.error_format != ErrorFormat::Json && inv.json_kinds.iter().any(|k| k == "diagnostic") {
                    inv.error_format = ErrorFormat::Json;
                }
            }
            "--target" => {
                let v = value("--target")?;
                if v != HOST {
                    return Err(usage(format!(
                        "cross-compilation is not implemented: `--target {v}` is not the host `{HOST}`"
                    )));
                }
                inv.target = v;
            }
            "--extern" => {
                let v = value("--extern")?;
                let (name, path) = match v.split_once('=') {
                    Some((name, path)) => (name, Some(path)),
                    None => (v.as_str(), None),
                };
                // `--extern proc_macro`, with no path, is how cargo names the one
                // sysroot crate a `--crate-type proc-macro` build is given: rustc
                // resolves it inside its own sysroot rather than from a file. This
                // build splices that surface into the crate that writes `extern
                // crate proc_macro;` (see `prelude::PROC_MACRO_CRATE`), so the flag
                // names what is already there and carries no file to read.
                if path.is_none() && name == "proc_macro" {
                    continue;
                }
                let path = path.ok_or_else(|| {
                    usage(format!(
                        "`--extern` wants name=path, got `{v}`: `proc_macro` is the one crate this build answers \
                         without a file, and every other crate is a metadata file it reads"
                    ))
                })?;
                inv.externs.push(Extern { name: name.to_owned(), path: PathBuf::from(path) });
            }
            "-L" => {
                let v = value("-L")?;
                // `-L kind=path`; the kind is a search ordering hint, not a filter.
                let path = v.split_once('=').map(|(_, p)| p).unwrap_or(&v);
                inv.codegen.link_search.push(path.to_owned());
            }
            "-l" => {
                let v = value("-l")?;
                inv.codegen.libs.push(v);
            }
            "--cfg" => inv.cfgs.push(value("--cfg")?),
            "--check-cfg" => {
                let _ = value("--check-cfg")?;
            }
            "--cap-lints" => {
                let level = value("--cap-lints")?;
                // A cap is applied after every other level flag, not where it is
                // written: parsing it here and applying it at the end is what keeps
                // `--cap-lints allow -A arithmetic_overflow` mean "allow".
                let cap = match level.as_str() {
                    "allow" => busty_diag::LintLevel::Allow,
                    "warn" => busty_diag::LintLevel::Warn,
                    "deny" => busty_diag::LintLevel::Deny,
                    // rustc accepts `forbid` here; as a cap it lowers nothing.
                    "forbid" => busty_diag::LintLevel::Forbid,
                    other => {
                        return Err(usage(format!(
                            "`--cap-lints {other}`: the level is one of allow, warn, deny or forbid"
                        )))
                    }
                };
                inv.cap_lints = Some(level);
                inv.lint_cap = Some(cap);
            }
            "-A" | "-W" | "-D" | "-F" | "--allow" | "--warn" | "--deny" | "--forbid"
            | "--force-warn" => {
                // The three lints this build's constant folder stands in for are
                // real lint names here, so a level for one of them is applied; a
                // name this build does not emit is accepted and has nothing to
                // apply to (cargo passes several).
                let name = value(&flag)?;
                if flag == "--force-warn" {
                    // A forced warning survives `--cap-lints`, so it is set apart
                    // from the other levels.
                    let _ = inv.lints.force_warn(&name);
                    continue;
                }
                let level = match flag.as_str() {
                    "-A" | "--allow" => busty_diag::LintLevel::Allow,
                    "-W" | "--warn" => busty_diag::LintLevel::Warn,
                    "-F" | "--forbid" => busty_diag::LintLevel::Forbid,
                    _ => busty_diag::LintLevel::Deny,
                };
                // A name this build does not emit is accepted and ignored; rustc
                // additionally warns `E0602` for an unknown name, which this build
                // does not (named in docs/busty-compiler-architecture.md §12). The
                // three names it does emit are the ones applied.
                let _ = inv.lints.set(&name, level);
            }
            "--print" => {
                let v = value("--print")?;
                let kind = match v.as_str() {
                    "file-names" => Print::FileNames,
                    "cfg" => Print::Cfg,
                    "sysroot" => Print::Sysroot,
                    "split-debuginfo" => Print::SplitDebugInfo,
                    "crate-name" => Print::CrateName,
                    "busty-memory" => Print::Memory,
                    "busty-ast-census" => Print::AstCensus,
                    "busty-backend" => Print::Backend,
                    other => {
                        return Err(usage(format!(
                            "`--print={other}` is not implemented (cargo's probe passes file-names, sysroot, \
                             split-debuginfo, crate-name and cfg)"
                        )))
                    }
                };
                inv.prints.push(kind);
            }
            "-C" => {
                let v = value("-C")?;
                apply_codegen(&mut inv, &v)?;
            }
            "-Z" => {
                return Err(usage("unstable options (`-Z`) are not implemented".to_owned()))
            }
            "--color" => {
                let _ = value("--color")?;
            }
            "--diagnostic-width" => {
                let _ = value("--diagnostic-width")?;
            }
            "--sysroot" | "--target-libdir" => {
                let _ = value(&flag)?;
            }
            "--" => {}
            other if other.starts_with('-') && other.len() > 1 && other != "-" => {
                return Err(usage(format!("unrecognized option: `{other}`")));
            }
            _ => inv.input = Some(PathBuf::from(raw)),
        }
    }

    if inv.crate_types.is_empty() {
        inv.crate_types.push(CrateType::Bin);
    }
    // `--test` is `cfg(test)` as well as a harness: an item behind
    // `#[cfg(test)]` exists in a test build and nowhere else.
    if inv.test && !inv.cfgs.iter().any(|cfg| cfg == "test") {
        inv.cfgs.push("test".to_owned());
    }
    if !saw_emit && !inv.prints.is_empty() {
        inv.emit = EmitSet::default();
    }
    // The lint cap applies after every other level flag, whatever order they were
    // written in.
    if let Some(cap) = inv.lint_cap {
        inv.lints.cap(cap);
    }
    Ok(inv)
}

fn apply_codegen(inv: &mut Invocation, spec: &str) -> Result<(), UsageError> {
    let (key, raw) = match spec.split_once('=') {
        Some((key, value)) => (key, Some(value)),
        None => (spec, None),
    };
    // Every flag this build takes is `key=value` except the boolean ones, which
    // rustc also accepts with the value left out (`-C prefer-dynamic` means `=yes`).
    // Cargo passes `prefer-dynamic` that way for every `--crate-type proc-macro`
    // build, so a crate could get its crate type in and still not be read at all.
    let c = &mut inv.codegen;
    match key {
        "opt-level" => {
            let value = required(spec, raw)?;
            c.opt_level = value.parse().map_err(|_| usage(format!("bad opt-level: `{value}`")))?
        }
        "debuginfo" => {
            let value = required(spec, raw)?;
            c.debuginfo = value.parse().map_err(|_| usage(format!("bad debuginfo: `{value}`")))?
        }
        "codegen-units" => {
            let value = required(spec, raw)?;
            c.codegen_units = value.parse().map_err(|_| usage(format!("bad codegen-units: `{value}`")))?
        }
        "debug-assertions" => c.debug_assertions = parse_bool(required(spec, raw)?)?,
        "overflow-checks" => c.overflow_checks = parse_bool(required(spec, raw)?)?,
        "embed-bitcode" => c.embed_bitcode = parse_bool(required(spec, raw)?)?,
        "prefer-dynamic" => c.prefer_dynamic = parse_bool(raw.unwrap_or("yes"))?,
        "panic" => {
            let value = required(spec, raw)?;
            c.panic = match value {
                "unwind" => PanicStrategy::Unwind,
                "abort" => PanicStrategy::Abort,
                other => return Err(usage(format!("unknown panic strategy: `{other}`"))),
            }
        }
        "metadata" => c.metadata = Some(required(spec, raw)?.to_owned()),
        "extra-filename" => c.extra_filename = required(spec, raw)?.to_owned(),
        "linker" => c.linker = Some(required(spec, raw)?.to_owned()),
        "link-arg" => c.link_args.push(required(spec, raw)?.to_owned()),
        "incremental" => c.incremental = Some(PathBuf::from(required(spec, raw)?)),
        "lto" => c.lto = required(spec, raw)?.to_owned(),
        "target-cpu" | "target-feature" | "rpath" | "split-debuginfo" | "strip"
        | "force-frame-pointers" | "symbol-mangling-version" | "relocation-model" => {
            let _ = raw;
        }
        other => return Err(usage(format!("unknown `-C` option: `{other}`"))),
    }
    Ok(())
}

/// The value of a `-C key=value` spec, or the usage error naming what arrived.
fn required<'a>(spec: &str, raw: Option<&'a str>) -> Result<&'a str, UsageError> {
    raw.ok_or_else(|| usage(format!("`-C` wants key=value, got `{spec}`")))
}

fn parse_bool(value: &str) -> Result<bool, UsageError> {
    match value {
        "yes" | "on" | "true" | "y" | "1" => Ok(true),
        "no" | "off" | "false" | "n" | "0" => Ok(false),
        other => Err(usage(format!("expected a boolean, got `{other}`"))),
    }
}

/// The name of the output path this invocation writes for \`kind\`, honoring -o.
pub fn output_path(inv: &Invocation, name: &str) -> PathBuf {
    match &inv.output {
        Some(path) => path.clone(),
        None => Path::new(&inv.out_dir).join(name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<OsString> {
        s.split_whitespace().map(OsString::from).collect()
    }

    /// The vector cargo actually produces for a library build, verbatim from
    /// `cargo build -v` on edition 2024, and the fields it must land in.
    #[test]
    fn a_cargo_library_invocation_is_accepted_whole() {
        let inv = parse_args(args(
            "--crate-name blueline --edition=2024 src/lib.rs --error-format=json \
             --json=diagnostic-rendered-ansi,artifacts,future-incompat --crate-type lib \
             --emit=dep-info,metadata,link -C embed-bitcode=no -C debuginfo=2 \
             -C metadata=3f9a1c -C extra-filename=-3f9a1c --out-dir /t/debug/deps \
             -C incremental=/t/debug/incremental -L dependency=/t/debug/deps \
             --extern clap=/t/debug/deps/libclap-9f.rlib --cfg feature=\"cli\" \
             --check-cfg cfg(docsrs,test) --cap-lints allow",
        ))
        .expect("cargo's own argv is accepted");
        assert_eq!(inv.crate_name, "blueline");
        assert_eq!(inv.edition, Edition::E2024);
        assert_eq!(inv.crate_types, vec![CrateType::Lib]);
        assert_eq!(inv.input.as_deref(), Some(Path::new("src/lib.rs")));
        assert!(inv.emit.link && inv.emit.metadata && inv.emit.dep_info);
        assert_eq!(inv.error_format, ErrorFormat::Json);
        assert_eq!(inv.codegen.debuginfo, 2);
        assert_eq!(inv.codegen.metadata.as_deref(), Some("3f9a1c"));
        assert_eq!(inv.codegen.extra_filename, "-3f9a1c");
        assert_eq!(inv.externs.len(), 1);
        assert_eq!(inv.cfgs, vec!["feature=\"cli\"".to_owned()]);
        assert!(inv.codegen.incremental.is_some(), "the flag is recorded");
    }

    /// `proc_macro` is a cfg rustc sets for a proc-macro build only, and cargo's
    /// probe asks for exactly that. Reporting it for a bin would tell a build script
    /// something rustc does not.
    #[test]
    fn proc_macro_cfg_follows_the_crate_type() {
        let bin = parse_args(args("--crate-name b --crate-type bin --print=cfg -")).expect("a bin probe");
        assert!(!bin.cfg_lines().iter().any(|line| line == "proc_macro"), "a bin build reported proc_macro");
        let pm = parse_args(args("--crate-name p --crate-type proc-macro --print=cfg -"))
            .expect("a proc-macro probe");
        assert!(pm.cfg_lines().iter().any(|line| line == "proc_macro"), "a proc-macro build lost its proc_macro");
    }

    /// Cargo's proc-macro invocation, verbatim from `cargo build -v` on a crate
    /// with `proc-macro = true`. Two flags in it are shaped unlike the rest of the
    /// argv: `-C prefer-dynamic` has no value, and `--extern proc_macro` has no
    /// path. Both were refusals, which made every `proc-macro = true` crate —
    /// `serde_derive`, `clap_derive`, every derive a user pulls in — fail before a
    /// line of it was read.
    #[test]
    fn a_cargo_proc_macro_invocation_is_accepted_whole() {
        let inv = parse_args(args(
            "--crate-name pmac --edition=2021 src/lib.rs --error-format=json \
             --json=diagnostic-rendered-ansi,artifacts,future-incompat --crate-type proc-macro \
             --emit=dep-info,link -C prefer-dynamic -C embed-bitcode=no -C debuginfo=2 \
             --check-cfg cfg(docsrs,test) --check-cfg cfg(feature,values()) \
             -C metadata=057ba87f04f79a60 -C extra-filename=-f927d90552e6b943 \
             --out-dir /t/debug/deps -C incremental=/t/debug/incremental \
             -L dependency=/t/debug/deps --extern proc_macro",
        ))
        .expect("cargo's own proc-macro argv is accepted");
        assert_eq!(inv.crate_types, vec![CrateType::ProcMacro]);
        assert!(inv.codegen.prefer_dynamic, "the flag is read as a preference");
        assert!(inv.externs.is_empty(), "`proc_macro` is spliced, not read from a file");
        assert!(inv.cfg_lines().iter().any(|line| line == "proc_macro"));
    }

    /// The value-less spelling is `prefer-dynamic`'s alone: every other `-C` flag
    /// this build reads still wants `key=value`, and says so by name, and
    /// `prefer-dynamic` also reads the explicit spellings rustc takes.
    #[test]
    fn only_a_boolean_codegen_flag_may_arrive_without_a_value() {
        for spec in ["-C prefer-dynamic=yes", "-C prefer-dynamic=no", "-C prefer-dynamic"] {
            let inv = parse_args(args(&format!("src/lib.rs --crate-name x {spec}"))).expect(spec);
            assert_eq!(inv.codegen.prefer_dynamic, spec != "-C prefer-dynamic=no");
        }
        let error = parse_args(args("src/lib.rs --crate-name x -C debuginfo")).unwrap_err();
        assert!(error.message.contains("`-C` wants key=value, got `debuginfo`"), "{}", error.message);
        let bare = parse_args(args("src/lib.rs --crate-name x --extern serde")).unwrap_err();
        assert!(bare.message.contains("`--extern` wants name=path, got `serde`"), "{}", bare.message);
    }

    /// Cargo's bin invocation as a newer cargo emits it, verbatim from a CI run on
    /// ubuntu-24.04: a `--json` kind cargo grew, and `--force-warn` glued to its
    /// value. The flag surface moves with cargo's version, and a compiler that
    /// cannot parse it is a compiler that cannot be `RUSTC`.
    #[test]
    fn a_newer_cargos_bin_invocation_is_accepted_whole() {
        let inv = parse_args(args(
            "--crate-name hello --edition=2024 src/main.rs --error-format=json \
             --json=diagnostic-rendered-ansi,artifacts,future-incompat,unused-externs-silent \
             --crate-type bin --emit=dep-info,link -C embed-bitcode=no -C debuginfo=2 \
             --check-cfg cfg(docsrs,test) --check-cfg cfg(feature,values()) \
             -C metadata=04e247529e07b477 --out-dir /t/debug/deps \
             --force-warn=unused_crate_dependencies",
        ))
        .expect("cargo's own argv is accepted");
        assert_eq!(inv.crate_name, "hello");
        assert_eq!(inv.crate_types, vec![CrateType::Bin]);
        assert!(inv.emit.link && inv.emit.dep_info);
        assert_eq!(inv.error_format, ErrorFormat::Json);
        assert_eq!(inv.codegen.extra_filename, "");
    }

    #[test]
    fn incremental_is_accepted_and_marked_ignored() {
        let inv = parse_args(args(
            "src/lib.rs --crate-name x --crate-type lib -C incremental=/t/inc",
        ))
        .unwrap();
        assert_eq!(inv.codegen.incremental.as_deref(), Some(Path::new("/t/inc")));
    }

    #[test]
    fn print_file_names_follows_rustc_naming() {
        let inv = parse_args(args(
            "- --crate-name ___ --crate-type lib --emit=metadata -C extra-filename=-abc --print=file-names",
        ))
        .unwrap();
        assert_eq!(inv.prints, vec![Print::FileNames]);
        assert_eq!(inv.file_names(), vec!["lib___-abc.rlib".to_owned(), "lib___-abc.rmeta".to_owned()]);
    }

    #[test]
    fn version_verbose_reports_a_host_and_a_release() {
        let inv = parse_args(args("-vV")).unwrap();
        let text = inv.verbose_version();
        assert!(text.contains("host: "));
        assert!(text.contains("release: "));
        assert!(inv.version_line().starts_with("rustc "));
    }

    /// A bump of the image format has to move an output cargo fingerprints, or a
    /// dependency keeps its older image and the reader's "rebuild the dependency"
    /// is a remedy nothing takes.
    #[test]
    fn version_verbose_names_the_image_format_the_reader_accepts() {
        let inv = parse_args(args("-vV")).unwrap();
        let text = inv.verbose_version();
        let line = format!("metadata-format: {}", busty_meta::MAGIC);
        assert!(text.contains(&line), "`-vV` does not report `{line}`; it says:\n{text}");
        let first = text.lines().next().unwrap_or_default();
        assert!(
            !first.contains(busty_meta::MAGIC),
            "the image format belongs on its own line, not in the version line every tool reads \
             as rustc's: {first}"
        );
    }

    #[test]
    fn a_foreign_target_is_refused_by_name() {
        let err = parse_args(args("--target aarch64-apple-darwin src/lib.rs")).unwrap_err();
        assert!(err.message.contains("aarch64-apple-darwin"));
        assert!(err.diags.has_errors());
    }

    #[test]
    fn an_unstable_flag_is_refused() {
        let err = parse_args(args("-Zunpretty=hir src/lib.rs")).unwrap_err();
        assert!(err.message.contains("-Z"));
    }

    #[test]
    fn a_response_file_is_expanded() {
        let dir = std::env::temp_dir().join(format!("bustc-args-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("args.rsp");
        std::fs::write(&path, "--crate-name from_file --crate-type lib").unwrap();
        let inv = parse_args(vec![OsString::from(format!("@{}", path.display()))]).unwrap();
        assert_eq!(inv.crate_name, "from_file");
        assert_eq!(inv.crate_types, vec![CrateType::Lib]);
    }

    #[test]
    fn linker_inputs_and_lto_are_recorded_rather_than_dropped() {
        let inv = parse_args(args(
            "src/lib.rs --crate-type lib -L native=/opt/lib -L dependency=/t/deps -l dylib=z -C lto=fat",
        ))
        .unwrap();
        assert_eq!(inv.codegen.link_search, vec!["/opt/lib".to_owned(), "/t/deps".to_owned()]);
        assert_eq!(inv.codegen.libs, vec!["dylib=z".to_owned()]);
        assert_eq!(inv.codegen.lto, "fat");
    }

    #[test]
    fn unknown_flags_are_diagnostics_not_prompts() {
        let err = parse_args(args("--frobnicate src/lib.rs")).unwrap_err();
        assert!(err.diags.items()[0].code.is_some(), "a refusal carries a code");
    }
}
