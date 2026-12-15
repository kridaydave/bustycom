//! A derive expanded by the compiler, end to end.
//!
//! The proc-macro crate is built by the real `rustc` (`--crate-type proc-macro`)
//! because a proc macro is a separate compilation unit; the *consumer* is built by
//! `bustc` through rustc's own interface (`--extern name=<dylib>`), and the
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

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The host binary beside the compiler, built on demand when the test invocation
/// did not build the whole workspace's binaries.
fn host_binary() -> PathBuf {
    let exe = bustc();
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
            "bustc-derive-{}-{name}",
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
        let mut command = Command::new(bustc());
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
        .join(format!("bustc-derive-{}-greeting", std::process::id()))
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
        .join(format!("bustc-derive-{}-token_count", std::process::id()))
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
fn an_expansion_that_completed_on_a_refused_api_is_never_emitted() {
    // The derive asks for an API this host refuses and then answers with a
    // complete `main`. The build has to fail naming the API: the program the
    // macro assembled from the host's default is not one the compiler may emit,
    // and `--emit=link` is asked for so a leaked expansion would leave a binary
    // that runs.
    let dylib = common::completes_fixture();
    let invocation = Invocation::new("completes", "#[derive(Completes)]\nstruct Greeter;\n")
        .with_extern("completes_derive", dylib)
        .with(&["--emit=link"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1), "a refused expansion must fail the build");
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY002"), "{stderr}");
    assert!(stderr.contains("a non-ASCII identifier"), "{stderr}");
    assert!(stderr.contains("`Completes`"), "{stderr}");
    assert!(
        !invocation.dir.join("out/derive_case-x").exists(),
        "the expansion was emitted despite the refusal"
    );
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
fn an_item_a_macro_produced_is_compiled_like_any_other() {
    // The `Fields` derive answers with `struct Inner { x: u8 }`. The data layer
    // compiles a named-field struct now, so the output is a real item the rest of
    // the pipeline lowers — and `main` is the derive's own, which proves the
    // derived item did not stop at being parseable.
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "fields",
        "#[derive(Fields)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(0), "{}", invocation.stderr(&output));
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
    let output = Command::new(bustc())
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
    // A host that could not be started is the machine, so the run has no verdict
    // about the crate and exits 2 — rustc's status for an invocation that could not
    // be served. `BUSTY007` is the code, not `BUSTY004` (the macro failing) and not
    // `BUSTY002` (a surface this build lacks).
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("BUSTY007"), "{stderr}");
    assert!(!stderr.contains("BUSTY004"), "{stderr}");
    assert!(!stderr.contains("BUSTY002"), "{stderr}");
    assert!(stderr.contains("/nonexistent/busty-macro-host"), "{stderr}");
}

#[test]
fn a_host_of_another_release_is_a_coded_refusal_naming_both_sides() {
    // A host from another release is a different build of `busty-macro-host`, and a
    // test cannot start a second build of the workspace inside itself. The foreign
    // end is a script that speaks the protocol and claims another identifier, which
    // is what the compiler's half of the check has to refuse: the stale host beside
    // a newer `bustc` is the case the check exists for, and it must never expand.
    use std::os::unix::fs::PermissionsExt;
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "other_release",
        "#[derive(Greeting)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    );
    let foreign = "busty-macro-host 0.0.1 protocol 1 rustc 0.0.1";
    let stub = invocation.dir.join("other-release-host.sh");
    std::fs::write(
        &stub,
        format!(
            "#!/bin/sh\nread line\nprintf '\\036{{\"seq\":1,\"ok\":true,\"protocol\":\"{foreign}\",\"macros\":\"derive:Greeting\"}}\\n'\n"
        ),
    )
    .expect("the stub host script");
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).expect("the stub is executable");
    let output = Command::new(bustc())
        .arg("--crate-name")
        .arg("derive_case")
        .arg("--edition=2024")
        .arg("--crate-type")
        .arg("bin")
        .arg(format!("--out-dir={}", invocation.dir.join("out").display()))
        .arg("--emit=metadata")
        .arg("--extern")
        .arg(format!("hello_derive={}", dylib.display()))
        .env("BUSTY_MACRO_HOST", &stub)
        .arg(invocation.dir.join("main.rs"))
        .output()
        .expect("the compiler runs");
    assert_eq!(output.status.code(), Some(1), "a refused build exits 1");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("BUSTY002"), "{stderr}");
    assert!(!stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains(foreign), "the diagnostic does not name the host's release: {stderr}");
    assert!(
        stderr.contains("the proc-macro bridge is one release on both sides"),
        "the diagnostic does not state the contract: {stderr}"
    );
    assert!(
        stderr.contains(busty_macro_host::process::identity()),
        "the diagnostic does not name this compiler's release: {stderr}"
    );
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
        .join(format!("bustc-derive-{}-chain", std::process::id()))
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
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("`Loop`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
    assert!(stderr.contains("without a bound"), "{stderr}");
    // The refusal is a depth, so it names the depth it reached ...
    assert!(stderr.contains("64 levels deep"), "{stderr}");
    // ... and the phase stops there: lowering the items produced before the bound
    // used to compile them and bury the cause under 64 duplicate-definition errors.
    assert!(!stderr.contains("E0428"), "the refusal was buried under the cascade it should stop: {stderr}");
}

#[test]
fn a_crate_of_independent_derives_is_not_a_recursion() {
    let dylib = common::fixture();
    // The bound is a depth, not a budget: a file of independent derives is ordinary
    // code (serde-shaped crates have hundreds), and none of these chains has a
    // second level.
    let mut source = String::new();
    for index in 0..100 {
        source.push_str(&format!("#[derive(Nothing)]\nstruct S{index};\n"));
    }
    source.push_str("fn main() {}\n");
    let build = Invocation::new("flat", &source)
        .with_extern("hello_derive", dylib)
        .with(&["--emit=metadata"])
        .run();
    assert_eq!(
        build.status.code(),
        Some(0),
        "a hundred independent derives were refused:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
}

#[test]
fn a_derive_that_multiplies_past_the_whole_crate_limit_is_refused_under_its_own_message() {
    let dylib = common::fixture();
    // Each expansion asks for three more, so the depth bound is far away when the
    // crate-wide limit is reached: the refusal must be its own, and must say so.
    let invocation = Invocation::new(
        "fan",
        "#[derive(Fan)]\nstruct Outer;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1), "a refused build exits 1");
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("`Fan`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
    assert!(stderr.contains("4096 expansions in one crate"), "{stderr}");
}

#[test]
fn a_derive_that_emits_an_error_diagnostic_is_a_coded_refusal() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "yeller",
        "#[derive(Yeller)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1), "a refused build exits 1");
    let stderr = invocation.stderr(&output);
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("`Yeller`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
    assert!(stderr.contains("the Yeller derive refuses this struct"), "{stderr}");
}

#[test]
fn a_derive_that_reads_every_literal_kind_compiles_and_prints_it() {
    let dylib = common::fixture();
    // `Quoted` parses one literal of every quoted form through `Literal::from_str`
    // and prints the text of each. The program's output is the evidence: a wrong
    // splice index turns every one of these into a `LexError` inside the macro.
    let build = Invocation::new("quoted", "#[derive(Quoted)]\nstruct Greeter;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    assert!(build.status.success(), "the build failed:\n{stderr}");
    let binary = std::env::temp_dir()
        .join(format!("bustc-derive-{}-quoted", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "\"hi\" | b\"hi\" | c\"hi\" | b'h' | 'h' | r\"hi\" | r#\"hi\"# | br\"hi\" | br#\"hi\"# | cr\"hi\" | cr#\"hi\"#\n"
    );
}

#[test]
fn a_derive_that_prints_without_a_newline_still_expands() {
    let dylib = common::fixture();
    let build = Invocation::new("partial", "#[derive(Partial)]\nstruct Greeter;\n")
        .with_extern("hello_derive", dylib)
        .with(&["--emit=link"])
        .run();
    let stderr = String::from_utf8_lossy(&build.stderr).into_owned();
    // The macro flushed "partial says hi" with no newline before the host wrote its
    // answer on the same pipe. Glued into one line, the client skipped it and then
    // waited for an answer that had already been written: the build hung.
    assert!(build.status.success(), "the build failed:\n{stderr}");
    let binary = std::env::temp_dir()
        .join(format!("bustc-derive-{}-partial", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Partial\n");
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
        .join(format!("bustc-derive-{}-chatty", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Chatty\n");
}

#[test]
fn a_derive_that_floods_the_hosts_stdout_is_refused_under_its_own_code() {
    let dylib = common::fixture();
    let invocation = Invocation::new(
        "flood",
        "#[derive(Flood)]\nstruct Greeter;\nfn main() { println!(\"unreachable\"); }\n",
    )
    .with_extern("hello_derive", dylib)
    .with(&["--emit=metadata"]);
    let output = invocation.run();
    assert_eq!(output.status.code(), Some(1), "a refused build exits 1");
    let stderr = invocation.stderr(&output);
    // The host was alive and the client gave up on its output, so the refusal has
    // its own code rather than `host/host-exited` — and it names the macro, which
    // the transport alone could not.
    assert!(stderr.contains("BUSTY004"), "{stderr}");
    assert!(stderr.contains("host/flooded"), "{stderr}");
    assert!(stderr.contains("`Flood`"), "{stderr}");
    assert!(stderr.contains("`hello_derive`"), "{stderr}");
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
        .join(format!("bustc-derive-{}-noisy", std::process::id()))
        .join("out/derive_case-x");
    let run = Command::new(&binary).output().expect("the built program runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from Noisy\n");
}
