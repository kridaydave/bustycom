//! `busty-macro-host`: the proc-macro host process, and the measurement harness
//! for the hosting choice.
//!
//! Two modes:
//!
//! - `serve` reads one request per line on stdin and answers one response per line
//!   on stdout. This is what the compiler spawns; the protocol lives in
//!   [`busty_macro_host::process`] and every response carries the host's own peak
//!   resident set, so a measurement of the host is a reading the host itself
//!   wrote.
//! - `measure --stage empty|load|expand|expand5` loads a fixture dylib, does the
//!   named work once and prints the process's peak resident set. `empty` loads
//!   nothing, so the difference between `load` and `empty` is what the dylib costs
//!   the compiler when it is loaded in-process, and `expand` minus `load` is one
//!   expansion's steady cost. `scripts/macro_host_cost.py` runs each stage in its
//!   own process (a peak cannot be reset) and writes the artifact.
//!
//! A process that runs arbitrary code deserves its own lifetime: a macro that
//! aborts, or a dylib the loader refuses, ends this process, and the compiler
//! reads a coded refusal off the closed pipe instead of dying with it.

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use busty_macro_host::json;
use busty_macro_host::process;
use busty_macro_host::process::{Response, RECORD_SEPARATOR};
use busty_macro_host::{ErrorCode, MacroError, ProcMacroCrate};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") | None => serve(),
        Some("measure") => {
            let options = match Options::parse(&args[1..]) {
                Ok(options) => options,
                Err(message) => {
                    let response = failure(&MacroError::new(ErrorCode::Io, message));
                    println!("{response}");
                    std::process::exit(2);
                }
            };
            measure(options);
        }
        // The identifier the other end of the pipe compares, printed verbatim:
        // two hosts can be told apart by running this, and the cost measurement
        // reads it back to fill the field its request must carry.
        Some("--version") | Some("-V") => println!("{}", process::identity()),
        Some(other) => {
            eprintln!("busty-macro-host: unknown mode `{other}` (serve | measure | --version)");
            std::process::exit(2);
        }
    }
}

/// Read requests until stdin closes.
///
/// Every answer is written behind [`RECORD_SEPARATOR`]: a macro under expansion
/// shares this process's stdout and may leave a line half-written, and the
/// separator is what tells the client where the answer starts inside such a line.
fn serve() {
    let mut host = ServeHost::default();
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let answer = host.handle(&line);
        if writeln!(stdout, "{RECORD_SEPARATOR}{answer}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}

#[derive(Default)]
struct ServeHost {
    crates: HashMap<PathBuf, ProcMacroCrate>,
    /// The host's peak resident set right after the first dylib was loaded: the
    /// floor an expansion is measured against, written by the process itself.
    load_vm_hwm_kb: Option<u64>,
}

impl ServeHost {
    /// Answer one request line, with the request's own `seq` echoed back.
    ///
    /// The macro under expansion writes to this process's stdout, so a line on
    /// the pipe is not necessarily an answer: the id is how the client tells its
    /// answer from whatever the macro printed.
    fn handle(&mut self, line: &str) -> String {
        let seq = json::parse_object(line)
            .and_then(|fields| json::field(&fields, "seq").and_then(|value| value.parse::<u64>().ok()))
            .unwrap_or(0);
        let mut answer = self.dispatch(line);
        if answer.starts_with('{') {
            answer.insert_str(1, &format!("\"seq\":{seq},\"protocol\":{},", json::quote(process::identity())));
        }
        answer
    }

    fn dispatch(&mut self, line: &str) -> String {
        let Some(fields) = json::parse_object(line) else {
            return failure(&MacroError::new(ErrorCode::Io, "the request is not a JSON object"));
        };
        // The identifier is read and compared before `ensure_loaded` can open a
        // dylib: after the load, a release difference is the ABI the dylib was
        // linked against and there is nothing left to check.
        if let Err(error) = agreement(json::field(&fields, "protocol")) {
            return failure(&error);
        }
        let path = json::field(&fields, "dylib").map(PathBuf::from);
        let op = json::field(&fields, "op").unwrap_or("");
        if path.is_none() || (op != "list" && op != "derive") {
            return failure(&MacroError::new(
                ErrorCode::Io,
                "a request needs `op` (list or derive) and `dylib`",
            ));
        }
        let path = path.expect("checked above");
        if let Err(error) = self.ensure_loaded(&path) {
            return failure(&error);
        }
        let load_vm_hwm_kb = self.load_vm_hwm_kb;
        let krate = self.crates.get(&path).expect("just loaded");
        let krate_name = krate.name().to_owned();
        match op {
            "list" => success(&krate_name, &Response {
                ok: true,
                protocol: None,
                crate_name: None,
                tokens: None,
                macros: krate.macros().into_iter().map(|m| (m.name.clone(), m.kind)).collect(),
                macro_helpers: krate.macros().into_iter().filter(|m| !m.helper_attributes.is_empty()).map(|m| (m.name.clone(), m.helper_attributes.clone())).collect(),
                peak_vm_hwm_kb: Some(vm_kb().0),
                vm_rss_kb: None,
                load_vm_hwm_kb,
                error: None,
            }),
            "derive" => {
                let name = json::field(&fields, "name").unwrap_or("");
                let input = json::field(&fields, "input").unwrap_or("");
                match krate.expand_derive(name, input) {
                    Ok(tokens) => success(&krate_name, &Response {
                        ok: true,
                        protocol: None,
                        crate_name: None,
                        tokens: Some(tokens),
                        macros: Vec::new(),
                        macro_helpers: Vec::new(),
                        peak_vm_hwm_kb: Some(vm_kb().0),
                        vm_rss_kb: None,
                        load_vm_hwm_kb,
                        error: None,
                    }),
                    Err(error) => failure(&error),
                }
            }
            _ => unreachable!("op was checked above"),
        }
    }

    fn ensure_loaded(&mut self, path: &Path) -> Result<(), MacroError> {
        if !self.crates.contains_key(path) {
            // SAFETY: both preconditions of `ProcMacroCrate::load` are met here.
            // (1) The path arrived from the compiler that spawned this host, which is
            // the trust boundary a linker uses for the same file; this process exists
            // to run the dylib's code, and loading it is its whole job. (2) The dylib
            // was built by the same rustc generation as this host, and the request
            // this load is serving said so: `dispatch` compares the compiler's
            // release identifier with this host's (`process::identity`) and refuses
            // the request before it reaches here, so a host from another generation
            // never opens a dylib. The compiler builds the dylib with the toolchain
            // this host was built by, and the generation is in the identifier for
            // that reason (`docs/proc-macro-hosting.md`, "The pin is the release
            // identifier both ends read").
            let krate = unsafe { ProcMacroCrate::load(path) }?;
            if self.load_vm_hwm_kb.is_none() {
                self.load_vm_hwm_kb = Some(vm_kb().0);
            }
            self.crates.insert(path.to_owned(), krate);
        }
        Ok(())
    }
}

/// The host's half of the identifier check: `theirs` is what the request said the
/// compiler speaks, and it must be [`process::identity`] exactly.
///
/// A request that names no identifier is refused too, not waved through: a client
/// from a build that does not say which release it is cannot be ordered against
/// this loader, and the one thing this loader must not do is open a dylib for a
/// bridge it cannot place.
fn agreement(theirs: Option<&str>) -> Result<(), MacroError> {
    let ours = process::identity();
    match theirs {
        Some(theirs) if theirs == ours => Ok(()),
        Some(theirs) => Err(MacroError::new(
            ErrorCode::ProtocolMismatch,
            format!("this host speaks `{ours}` and the compiler that spawned it speaks `{theirs}`: {}", process::ONE_RELEASE),
        )),
        None => Err(MacroError::new(
            ErrorCode::ProtocolMismatch,
            format!(
                "the compiler that spawned this host sent no release identifier, and this host speaks `{ours}`: {}",
                process::ONE_RELEASE
            ),
        )),
    }
}

fn success(krate: &str, response: &Response) -> String {
    let mut out = String::from("{\"ok\":true,\"crate\":");
    out.push_str(&json::quote(krate));
    if let Some(tokens) = &response.tokens {
        out.push_str(",\"tokens\":");
        out.push_str(&json::quote(tokens));
    }
    if !response.macros.is_empty() {
        let list = response
            .macros
            .iter()
            .map(|(name, kind)| format!("{}:{name}", kind.as_str()))
            .collect::<Vec<_>>()
            .join(";");
        out.push_str(",\"macros\":");
        out.push_str(&json::quote(&list));
    }
    if !response.macro_helpers.is_empty() {
        let list = response
            .macro_helpers
            .iter()
            .map(|(name, helpers)| format!("{name}={}", helpers.join(",")))
            .collect::<Vec<_>>()
            .join(";");
        out.push_str(",\"macro_helpers\":");
        out.push_str(&json::quote(&list));
    }
    if let Some(peak) = response.peak_vm_hwm_kb {
        out.push_str(&format!(",\"peak_vm_hwm_kb\":{peak}"));
    }
    out.push_str(&format!(",\"vm_rss_kb\":{}", vm_kb().1));
    if let Some(load) = response.load_vm_hwm_kb {
        out.push_str(&format!(",\"load_vm_hwm_kb\":{load}"));
    }
    out.push('}');
    out
}

fn failure(error: &MacroError) -> String {
    let mut out = String::from("{\"ok\":false,\"code\":");
    out.push_str(&json::quote(error.code.as_str()));
    out.push_str(",\"message\":");
    out.push_str(&json::quote(&error.message));
    if let Some(krate) = &error.krate {
        out.push_str(",\"crate\":");
        out.push_str(&json::quote(krate));
    }
    if let Some(name) = &error.macro_name {
        out.push_str(",\"macro\":");
        out.push_str(&json::quote(name));
    }
    out.push_str(&format!(",\"peak_vm_hwm_kb\":{},\"vm_rss_kb\":{}", vm_kb().0, vm_kb().1));
    out.push('}');
    out
}

/// `VmHWM` and `VmRSS` of this process, in kB, or zeros where `/proc` does not
/// exist (a platform without `/proc` reports zero rather than inventing a number).
fn vm_kb() -> (u64, u64) {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else { return (0, 0) };
    let mut peak = 0;
    let mut resident = 0;
    for line in status.lines() {
        let mut fields = line.split_whitespace();
        match (fields.next(), fields.next()) {
            (Some("VmHWM:"), Some(value)) => peak = value.parse().unwrap_or(0),
            (Some("VmRSS:"), Some(value)) => resident = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    (peak, resident)
}

struct Options {
    stage: String,
    dylib: Option<PathBuf>,
    macro_name: String,
    input: String,
}

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Options {
            stage: String::new(),
            dylib: None,
            macro_name: "Greeting".to_owned(),
            input: "struct Greeter;".to_owned(),
        };
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            match arg.as_str() {
                "--stage" => options.stage = rest.next().ok_or("--stage wants a value")?.clone(),
                "--dylib" => options.dylib = Some(PathBuf::from(rest.next().ok_or("--dylib wants a value")?)),
                "--macro" => options.macro_name = rest.next().ok_or("--macro wants a value")?.clone(),
                "--input" => options.input = rest.next().ok_or("--input wants a value")?.clone(),
                other => return Err(format!("unknown argument `{other}`")),
            }
        }
        match options.stage.as_str() {
            "empty" => {}
            "load" | "expand" | "expand5" => {
                if options.dylib.is_none() {
                    return Err(format!("--stage {} wants --dylib", options.stage));
                }
            }
            "" => return Err("--stage is required (empty | load | expand | expand5)".to_owned()),
            other => return Err(format!("unknown stage `{other}` (empty | load | expand | expand5)")),
        }
        Ok(options)
    }
}

/// One stage of the hosting measurement, in its own process.
///
/// The reading is printed either way, so a failed stage still says what it did;
/// the exit status is what `scripts/macro_host_cost.py` gates on. A stage that
/// could not load the dylib, or expanded fewer times than its name claims, exits
/// non-zero: a zero-expansion `expand` row is a stage that did nothing, and a
/// measurement of nothing is not a measurement.
fn measure(options: Options) {
    let started = std::time::Instant::now();
    let expected = match options.stage.as_str() {
        "empty" | "load" => 0,
        "expand" => 1,
        "expand5" => 5,
        _ => unreachable!("stage was checked"),
    };
    let dylib_bytes = options
        .dylib
        .as_ref()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let mut tokens_len = 0u64;
    let mut expansions = 0u32;
    let mut error: Option<MacroError> = None;
    let stage_is_empty = options.stage == "empty";
    if let Some(path) = options.dylib.as_ref().filter(|_| !stage_is_empty) {
        // SAFETY: the stage names a fixture dylib this harness built with the real
        // rustc; running its code in this short-lived process is the measurement.
        let loaded = unsafe { ProcMacroCrate::load(path) };
        match loaded {
            Err(why) => error = Some(why),
            Ok(krate) => {
                let count = expected;
                for _ in 0..count {
                    match krate.expand_derive(&options.macro_name, &options.input) {
                        Ok(tokens) => {
                            tokens_len += tokens.len() as u64;
                            expansions += 1;
                        }
                        Err(why) => {
                            error = Some(why);
                            break;
                        }
                    }
                }
            }
        }
    }
    let (peak, resident) = vm_kb();
    let mut out = String::from("{\"stage\":");
    out.push_str(&json::quote(&options.stage));
    out.push_str(&format!(
        ",\"vm_hwm_kb\":{peak},\"vm_rss_kb\":{resident},\"dylib_bytes\":{dylib_bytes},\
         \"expansions\":{expansions},\"tokens_len\":{tokens_len},\"wall_ns\":{}",
        started.elapsed().as_nanos()
    ));
    if let Some(path) = &options.dylib {
        out.push_str(",\"dylib\":");
        out.push_str(&json::quote(&path.display().to_string()));
    }
    out.push_str(",\"rustc\":");
    out.push_str(&json::quote(busty_macro_host::rustc_release()));
    out.push_str(",\"host\":");
    out.push_str(&json::quote(&hostname()));
    if let Some(error) = &error {
        out.push_str(",\"error\":");
        out.push_str(&json::quote(&error.sentence()));
    }
    out.push('}');
    println!("{out}");
    let failed = match &error {
        Some(why) => Some(why.sentence()),
        None if expansions != expected => Some(format!(
            "the stage asks for {expected} expansion(s) and produced {expansions}"
        )),
        None => None,
    };
    if let Some(reason) = failed {
        eprintln!("busty-macro-host: measure --stage {} failed: {reason}", options.stage);
        std::process::exit(1);
    }
}

fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_else(|_| "unknown".to_owned())
}
