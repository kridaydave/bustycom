//! A derive expanded by the compiler, end to end.
//!
//! The proc-macro crate is built by the real `rustc` (`--crate-type proc-macro`)
//! because a proc macro is a separate compilation unit; the *consumer* is built by
//! `bustyc` through rustc's own interface (`--extern name=<dylib>`), and the
//! executable it produces is run. What that proves, in order: the dylib's
//! declarations were registered, the item crossed the `proc_macro` bridge, the
//! tokens came back, this compiler parsed them, and everything after expansion
//! compiled the result.
//!
//! The failure modes are here too, because each is a claim about what the
//! compiler does with a macro that misbehaves: a panic, a refused API, output that
//! does not parse, and output this compiler cannot yet compile are each a coded
//! refusal naming the macro and its crate — never a crash, never silence.
//!
//! It needs the LLVM IR assembler and `cc` the shipped build requires, so their
//! absence fails the test rather than skipping it.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustyc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustyc"))
}

/// The host binary beside the compiler, built on demand when the test invocation
/// did not build the whole workspace's binaries.
fn host_binary() -> PathBuf {
    let exe = bustyc();
    let dir = exe.parent().expect("the compiler's directory");
    let candidate = dir.join("busty-macro-host");
    if candidate.is_file() {
        return candidate;
    }
    let workspace = common::repo_root().join("compiler");
    let build = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned()))
        .args(["build", "--quiet", "-p", "busty-macro-host"])
        .current_dir(&workspace)
        .status()
        .expect("cargo builds the host");
    assert!(build.success(), "building busty-macro-host failed");
    assert!(candidate.is_file(), "the host was not built at {}", candidate.display());
    candidate
}

struct Invocation {
    dir: PathBuf,
    externs: Vec<(String, PathBuf)>,
    extra: Vec<String>,
}

impl Invocation {
    fn new(name: &str, source: &str) -> Invocation {
        let dir = std::env::temp_dir().join(format!(
            "bustyc-derive-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("out")).expect("a scratch directory");
        std::fs::write(dir.join("main.rs"), source).expect("a source file");
        Invocation { dir, externs: Vec::new(), extra: Vec::new() }
    }

    fn with_extern(mut self, name: &str, path: &Path) -> Invocation {
        self.externs.push((name.to_owned(), path.to_owned()));
        self
    }

    fn with(mut self, args: &[&str]) -> Invocation {
        self.extra.extend(args.iter().map(|arg| (*arg).to_owned()));
        self
    }

    fn run(&self) -> std::process::Output {
        let mut command = Command::new(bustyc());
        command
            .arg("--crate-name")
            .arg("derive_case")
            .arg("--edition=2024")
            .arg("--crate-type")
            .arg("bin")
            .arg(format!("--out-dir={}", self.dir.join("out").display()))
            .arg("-C")
            .arg("extra-filename=-x")
            .env("BUSTY_MACRO_HOST", host_binary());
        for (name, path) in &self.externs {
            command.arg("--extern").arg(format!("{name}={}", path.display()));
        }
        command.args(&self.extra).arg(self.dir.join("main.rs"));
        command.output().expect("the compiler runs")
    }

    fn stderr(&self, output: &std::process::Output) -> String {
        String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

#[test]
fn a_derive_expands_and_the_program_runs() {
    let dylib = common::fixture();
    let build = Invocation::new("greeting", "#[derive(Greeting)]\nstruct Greeter;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    assert!(build.status.success(), "the build failed:\n{stderr}");

    let binary = std::env::temp_dir()
        .join(format!("bustyc-derive-{}-greeting", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert!(run.status.success(), "the program exited {:?}", run.status);
    // The name was read off the derive's *input* token stream by the dylib, so
    // this line is evidence the item crossed the bridge.
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Greeter\n");
}

#[test]
fn the_token_tree_api_reaches_a_derive_that_reads_its_input() {
    let dylib = common::fixture();
    let build = Invocation::new("token_count", "#[derive(TokenCount)]\nstruct Greeter;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    assert!(build.status.success(), "{}", String::from_utf8_lossy(&build.stderr));
    let binary = std::env::temp_dir()
        .join(format!("bustyc-derive-{}-token_count", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "3 tokens\n");
}

#[test]
fn a_panicking_derive_is_a_coded_refusal_naming_macro_and_crate() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "panicky",
        "#[derive(Panicky)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1), "a refused build exits 1");
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("`Panicky`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
    assert!(stderr.contains("refuses every struct"), "{stderr}");
}

#[test]
fn an_unimplemented_api_inside_the_macro_is_refused_by_name() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "unicode",
        "#[derive(Unicode)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1));
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY002"), "{stderr}");
    assert!(stderr.contains("a non-ASCII identifier"), "{stderr}");
    assert!(stderr.contains("`Unicode`"), "{stderr}");
}

#[test]
fn an_expansion_that_does_not_parse_is_refused_with_the_parse_error() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "garbage",
        "#[derive(Garbage)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1));
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("do not parse as items"), "{stderr}");
    assert!(stderr.contains("`#[derive(Garbage)]`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
}

#[test]
fn an_item_the_compiler_cannot_compile_names_the_macro_that_produced_it() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "fields",
        "#[derive(Fields)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1));
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY002"), "{stderr}");
    assert!(stderr.contains("`#[derive(Fields)]` from crate `hello_derive`"), "{stderr}");
    assert!(stderr.contains("1 named field"), "{stderr}");
}

#[test]
fn a_derive_no_linked_crate_declares_is_refused_by_name() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "unknown",
        "#[derive(Nope)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1));
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY002"), "{stderr}");
    assert!(stderr.contains("`Nope`"), "{stderr}");
    assert!(stderr.contains("not declared by any proc-macro crate"), "{stderr}");
}

#[test]
fn a_refusal_in_json_carries_its_code_for_cargo() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "json",
        "#[derive(Panicky)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata", "--error-format=json"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1));
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("\"code\":{\"code\":\"BUSTY004\""), "{stderr}");
    assert!(stderr.contains("\"level\":\"error\""), "{stderr}");
}

#[test]
fn a_missing_host_binary_is_a_coded_refusal_not_a_silent_fallback() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "no_host",
        "#[derive(Greeting)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = Command::new(bustyc())
        .arg("--crate-name")
        .arg("derive_case")
        .arg("--edition=2024")
        .arg("--crate-type")
        .arg("bin")
        .arg(format!("--out-dir={}", invocation.dir.join("out").display()))
        .arg("--emit=metadata")
        .arg("--extern")
        .arg(format!("hello_derive={}", dylib.display()))
        .env("BUSTY_MACRO_HOST", "/nonexistent/busty-macro-host")
        .arg(invocation.dir.join("main.rs"))
        .output()
        .expect("the compiler runs");
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("/nonexistent/busty-macro-host"), "{stderr}");
}

#[test]
fn a_derive_that_returns_a_deriving_struct_is_expanded_to_a_fixpoint() {
    let dylib = common::fixture();
    let build = Invocation::new("chain", "#[derive(Chain)]\nstruct Outer;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    // Without the fixpoint the nested `#[derive(Greeting)]` never expands, so
    // nothing defines `main` and the binary crate is refused (E0601). The build
    // succeeding is half the evidence; the printed name is the other half.
    assert!(build.status.success(), "the build failed:\n{stderr}");
    let binary = std::env::temp_dir()
        .join(format!("bustyc-derive-{}-chain", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Inner\n");
}

#[test]
fn a_derive_that_never_stops_producing_derives_is_refused_at_the_bound() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "looping",
        "#[derive(Loop)]\nstruct Outer;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1), "a refused build exits 1");
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY003"), "{stderr}");
    assert!(stderr.contains("`Loop`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
    assert!(stderr.contains("without a bound"), "{stderr}");
}

#[test]
fn a_derive_that_prints_to_stdout_still_expands() {
    let dylib = common::fixture();
    let build = Invocation::new("chatty", "#[derive(Chatty)]\nstruct Greeter;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    // The macro writes "chatty says hi" lines onto the host's stdout, the same
    // pipe the answers arrive on; a client that reads the next line as its
    // answer reports the host as gone while it is alive.
    assert!(build.status.success(), "the build failed:\n{stderr}");
    assert!(!stderr.contains("host"), "the macro's output was read as the host's answer:\n{stderr}");
    let binary = std::env::temp_dir()
        .join(format!("bustyc-derive-{}-chatty", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Chatty\n");
}

#[test]
fn a_derive_that_writes_a_lot_to_stderr_does_not_hang_the_host() {
    let dylib = common::fixture();
    let build = Invocation::new("noisy", "#[derive(Noisy)]\nstruct Greeter;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    assert!(build.status.success(), "the build failed:\n{}", String::from_utf8_lossy(&build.stderr));
    let binary = std::env::temp_dir()
        .join(format!("bustyc-derive-{}-noisy", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Noisy\n");
}
