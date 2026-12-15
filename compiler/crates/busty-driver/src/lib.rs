//! The driver: phase order, the seams between phases, and the `cc` link.
//!
//! The order below is the design's central claim, and it is the one thing this
//! skeleton fixes for the four threads that write the phases. Two of these
//! boundaries are not rustc's:
//!
//! - **Expansion sits between parse and lower**, because a macro produces items
//!   and the store only ever sees items. A crate's tokens are expanded one file at
//!   a time, on the parse phase's budget, not the crate's.
//! - **Coherence is a pass of its own, after registration and before any body.**
//!   A per-item check cannot run inside the body pass: a call in an early body
//!   resolves through an impl declared later in the crate, so every impl header
//!   is registered first, then coherence runs once, then the body pass fuses
//!   check → MIR → borrowck → mono → codegen → drop for one item at a time
//!   (`docs/typeck-per-item.md` §4). That is one more phase boundary than rustc
//!   has, and it is where the per-item premise is argued rather than assumed.
//!
//! Every phase reports its own resident bytes through [`busty_span::Footprint`],
//! and `bustc --print=busty-memory` dumps the rows the budget table is written
//! in. A phase's budget is therefore something the compiler can be asked for, not
//! only something the document claims.

pub mod accounting;
pub mod cli;
pub mod derive;
pub mod doctest;
pub mod macros;
pub mod pipeline;
pub mod prelude;
pub mod sha256;

pub use cli::{CrateType, Edition, EmitSet, Invocation, Print};
pub use pipeline::{Phase, Session, PHASE_ORDER};

/// Return freed heap pages to the kernel. The compiler's phases are
/// bursty: the parse builds a whole `syn` tree per file and drops it, and
/// registration builds the resolver while the parsed headers are still
/// live. glibc keeps freed blocks in its arenas, so RSS — the number every
/// memory claim in this repository is priced in — reads the *transient*
/// peak of the largest burst, not the live set. Trimming at the phase
/// boundaries the stamps already mark (see `pipeline::PhaseStamps::stamp`)
/// makes the resident set track live heap again. `malloc_trim` is glibc; a libc
/// without the symbol (musl) fails the link rather than building a compiler whose
/// trim is silently absent.
// SAFETY: `malloc_trim` is glibc's, declared here with its exact C signature —
// `int malloc_trim(size_t)` — and the declaration is gated on the same
// `target_os = "linux"` as the only call, so the symbol resolves at link time to
// that function or the build fails there rather than at run time.
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn malloc_trim(pad: usize) -> i32;
}

#[cfg(target_os = "linux")]
pub fn trim_heap() {
    // SAFETY: `malloc_trim` takes its per-arena locks, so it is callable from any
    // thread and from a process that is allocating on another; `0` is the
    // documented argument meaning "trim every arena as far as possible". The
    // return value says how much was released and is deliberately ignored.
    unsafe {
        malloc_trim(0);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn trim_heap() {}

/// The exit status rustc's callers expect: 0 for a build that finished, 1 for a
/// compilation error (including a refusal to compile something), 101 for an
/// internal error. [`Status::Unusable`] is the fourth: the invocation could not
/// be served at all, so there is no verdict about any program — bad input, or a
/// host that could not do what the build asked of it (see
/// [`busty_diag::Code::HOST_FAILURE`]). `docs/exit-codes.md` is the mapping.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Success,
    Failure,
    Ice,
    Unusable,
}

impl Status {
    pub fn code(self) -> i32 {
        match self {
            Status::Success => 0,
            Status::Failure => 1,
            Status::Ice => 101,
            Status::Unusable => 2,
        }
    }
}

/// The hook that turns a panic into rustc's ICE exit, whatever the panic
/// strategy is.
///
/// The release profile builds this binary with `panic = "abort"` — the unwind
/// tables are a seventh of the file and the peak this compiler reports is its own
/// pages — and an aborting panic exits 134 with no chance to flush. Under
/// `panic = "unwind"` the worker thread's join in `main` was the one place that
/// read a panic and answered 101; under abort nothing can read it, so the hook
/// does, before either strategy acts. It prints through the previous hook (the
/// line a reader sees is unchanged), flushes both streams (`process::exit` runs
/// no destructors, and a piped `--print` block is still in `print!`'s buffer),
/// and exits 101, the status rustc gives its own ICEs.
pub fn install_ice_hook() {
    use std::io::Write;
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        std::process::exit(Status::Ice.code());
    }));
}

/// Run one invocation. This is the whole of `bustc`'s behaviour: parse, print or
/// compile, emit diagnostics in the requested format, return rustc's status.
pub fn run<I: IntoIterator<Item = std::ffi::OsString>>(args: I) -> Status {
    use std::io::Write;

    let argv: Vec<std::ffi::OsString> = args.into_iter().collect();
    // `cargo test`'s doc stage is rustdoc's shape, not rustc's, and rustdoc is the
    // one place a dependent crate's image is decoded by somebody else's encoder.
    // `RUSTDOC=bustc` therefore serves the stage here, before any rustc flag is
    // read: `--test-run-directory` is a flag this compiler does not have and a
    // `--test` line's snippet semantics are none of the compile's.
    if doctest::invoked_as_rustdoc(&argv) {
        return doctest::run(&argv);
    }
    // The format has to be read before the parse can fail, or a bad argument would
    // answer a JSON build with a human line — and cargo classifies on `code.code`,
    // so a refusal that carries no code is a refusal a build system cannot read.
    let json = wants_json(&argv);
    let inv = match cli::parse_args(argv) {
        Ok(inv) => inv,
        Err(err) => {
            for diagnostic in err.diags.items() {
                let rendered = busty_diag::render_human(diagnostic, None);
                if json {
                    let _ = busty_diag::write_json(&mut std::io::stderr(), diagnostic, Some(&rendered));
                } else {
                    let _ = std::io::stderr().write_all(rendered.as_bytes());
                }
            }
            return Status::Failure;
        }
    };

    if inv.help {
        print!("{}", HELP);
        return Status::Success;
    }
    if inv.version {
        println!("{}", inv.version_line());
        return Status::Success;
    }
    if inv.verbose_version {
        print!("{}", inv.verbose_version());
        return Status::Success;
    }
    if !inv.prints.is_empty()
        && !Session::is_print_memory(&inv)
        && !Session::is_print_ast_census(&inv)
    {
        // Cargo's target-specific probe passes five of these in one invocation and
        // reads the answers positionally, one block after another with no blank
        // line between them — the shape rustc prints.
        let mut out = String::new();
        for kind in &inv.prints {
            match kind {
                Print::FileNames => {
                    for name in inv.file_names() {
                        out.push_str(&name);
                        out.push('\n');
                    }
                }
                Print::Cfg => {
                    for line in inv.cfg_lines() {
                        out.push_str(&line);
                        out.push('\n');
                    }
                }
                Print::Sysroot => {
                    // This build has no sysroot: the line names the compiler's own
                    // directory so cargo's probe parses, and nothing is ever looked
                    // up under it (there is no `.rmeta` this compiler reads).
                    out.push_str(&compiler_dir());
                    out.push('\n');
                }
                Print::SplitDebugInfo => {
                    for line in Invocation::split_debuginfo_lines() {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
                Print::CrateName => {
                    out.push_str(&inv.crate_name);
                    out.push('\n');
                }
                Print::Backend => {
                    out.push_str(pipeline::selected_backend().describe());
                    out.push('\n');
                }
                Print::Memory => {}
                Print::AstCensus => {}
            }
        }
        print!("{out}");
        return Status::Success;
    }

    let mut session = Session::new(&inv);
    let status = pipeline::compile(&inv, &mut session);
    // A run asked to stop at a boundary it never reached has no reading for it:
    // printing the last boundary's counters instead would be a number for a
    // moment this build did not have.
    if Session::is_print_memory(&inv) && !session.refused_stop() {
        session.print_memory();
    }
    // The census is a count of the tree this run built, so it is printed only when
    // the run built one: a refusal before the parse has nothing to count and says
    // so with no rows rather than with the prelude's.
    if Session::is_print_ast_census(&inv) {
        session.print_ast_census();
    }
    // What the fast body parser refused, and so what `syn` read a second time:
    // the work list for the fallback. Off unless `BUSTY_BODY_REFUSALS` is set, and
    // printed after the diagnostics so a run that refused a body still reads as a
    // refusal with the count under it.
    if busty_syntax::fast::refusals::enabled() {
        let tally = busty_syntax::fast::refusals::snapshot();
        if tally.attempts > 0 {
            let _ = std::io::stderr().write_all(busty_syntax::fast::refusals::report(&tally).as_bytes());
        }
    }
    session.emit(std::io::stderr()).unwrap_or(());
    let _ = std::io::stderr().flush();
    status
}

/// Whether the invocation asked for machine-readable diagnostics, read from the
/// raw argv so it survives a parse that failed.
pub fn wants_json(argv: &[std::ffi::OsString]) -> bool {
    for (i, arg) in argv.iter().enumerate() {
        let text = arg.to_string_lossy();
        if text == "--error-format" {
            // The *value* decides: matching the bare token answered
            // `--error-format human` with a JSON object, which is the format bug
            // the round-4 review found behind my own disposition.
            return argv.get(i + 1).map(|v| v.to_string_lossy() == "json").unwrap_or(false);
        }
        if let Some(value) = text.strip_prefix("--error-format=") {
            return value == "json";
        }
        if let Some(value) = text.strip_prefix("--json=") {
            if value.split(',').any(|kind| kind.contains("diagnostic")) {
                return true;
            }
        }
    }
    false
}

/// The binary this driver runs in. The doc-test stage compiles its snippets by
/// running it again, so the snippet is built by the same compiler that built the
/// crate — never by one resolved from `PATH`.
pub(crate) fn compiler_exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|_| std::path::PathBuf::from("bustc"))
}

/// The directory `bustc` runs from, for the one `--print=sysroot` line.
fn compiler_dir() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|p| p.display().to_string()))
        .unwrap_or_default()
}

pub const HELP: &str = "\
busty compiler — a drop-in RUSTC

  bustc [OPTIONS] INPUT

  --crate-name NAME          --crate-type bin|lib|rlib|dylib|cdylib|staticlib|proc-macro
  --edition 2015|2018|2021|2024   --emit link,metadata,dep-info,obj
  -o PATH  --out-dir DIR  -L KIND=PATH  -l KIND=NAME  --extern NAME=PATH
  --cfg SPEC  --check-cfg SPEC  --cap-lints LEVEL  -A/-W/-D/-F LINT
  -C opt-level=N  -C debuginfo=N  -C codegen-units=N  -C metadata=HASH
  -C extra-filename=SUFFIX  -C linker=CC  -C link-arg=ARG  -C incremental=DIR (accepted, ignored)
  --print file-names|cfg|sysroot|split-debuginfo|crate-name|busty-memory|busty-backend
  -vV  --version  --help

Exit status: 0 finished, 1 compilation error (a program error, or a bad argument),
             101 internal error, 2 the machine failed (an output that could not be
               written, a file that could not be read, a linker that would not
               run): nothing about the program was decided. docs/exit-codes.md.
";
