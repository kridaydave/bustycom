//! The host against real, rustc-built dylibs: one working derive, and each named
//! failure mode as a coded refusal rather than a crash.

mod common;

use busty_macro_host::process::{HostProcess, Request};
use busty_macro_host::{crate_name, find_prefixed, ErrorCode, MacroKind, ProcMacroCrate, DECLS_SYMBOL_PREFIX};

#[test]
fn the_fixture_is_built_by_the_same_compiler_as_the_host() {
    // The bridge is one protocol spoken by two binaries: a mismatch here would
    // make every other test in this file meaningless rather than failing.
    assert_eq!(
        common::rustc_release(),
        busty_macro_host::rustc_release(),
        "the fixture dylib and the host must be built by one rustc generation"
    );
}

#[test]
fn the_declarations_symbol_is_found_and_names_the_crate() {
    let bytes = std::fs::read(common::fixture()).expect("the fixture dylib");
    let symbol = find_prefixed(&bytes, DECLS_SYMBOL_PREFIX).expect("a declarations symbol");
    assert!(symbol.starts_with("__rustc_proc_macro_decls_"), "{symbol}");
    assert!(symbol.ends_with("__"), "{symbol}");
    assert_eq!(crate_name(&bytes, common::fixture()), "hello_derive");
}

#[test]
fn a_real_derive_expands_and_reads_its_input() {
    // SAFETY: the fixture is built by this test from this repository's source; the
    // process is the test binary, which is the same trust boundary as its own code.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    assert_eq!(krate.name(), "hello_derive");
    let tokens = krate.expand_derive("Greeting", "struct Greeter;").expect("the derive expands");
    // The struct's name came off the input token stream, which is the evidence
    // that the item crossed the bridge rather than being assumed.
    assert!(tokens.contains("hello from Greeter"), "{tokens}");
    assert!(tokens.contains("fn main"), "{tokens}");
}

#[test]
fn the_tree_api_lets_a_derive_count_its_input() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let tokens = krate.expand_derive("TokenCount", "struct Greeter;").expect("the derive expands");
    // `struct`, `Greeter`, `;` — three token trees, counted by the macro itself
    // through `ts_into_trees`.
    assert!(tokens.contains("3 tokens"), "{tokens}");
}

#[test]
fn a_loaded_crate_lists_its_macros_with_kinds() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let macros = krate.macros();
    let derive_names: Vec<&str> = macros
        .iter()
        .filter(|m| m.kind == MacroKind::Derive)
        .map(|m| m.name.as_str())
        .collect();
    assert!(derive_names.contains(&"Greeting"), "{derive_names:?}");
    assert!(macros.iter().any(|m| m.name == "around" && m.kind == MacroKind::Attribute));
    assert!(macros.iter().any(|m| m.name == "bang" && m.kind == MacroKind::FunctionLike));
}

#[test]
fn a_panicking_derive_is_a_coded_refusal() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let error = krate.expand_derive("Panicky", "struct Greeter;").expect_err("the macro panics");
    assert_eq!(error.code, ErrorCode::Panicked);
    assert_eq!(error.macro_name.as_deref(), Some("Panicky"));
    assert_eq!(error.krate.as_deref(), Some("hello_derive"));
    assert!(error.message.contains("refuses every struct"), "{}", error.message);
}

#[test]
fn an_unimplemented_api_is_refused_by_name() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let error = krate.expand_derive("Unicode", "struct Greeter;").expect_err("the API is refused");
    assert_eq!(error.code, ErrorCode::ApiNotImplemented);
    assert!(error.message.contains("does not implement"), "{}", error.message);
    assert!(error.message.contains("a non-ASCII identifier"), "{}", error.message);
    assert_eq!(error.macro_name.as_deref(), Some("Unicode"));
}

#[test]
fn a_wrong_kind_is_refused_by_kind() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let error = krate.expand_derive("around", "struct Greeter;").expect_err("an attribute is not a derive");
    assert_eq!(error.code, ErrorCode::WrongKind);
    assert!(error.message.contains("attribute"), "{}", error.message);
}

#[test]
fn a_missing_macro_names_the_crate() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let error = krate.expand_derive("Nope", "struct Greeter;").expect_err("there is no such macro");
    assert_eq!(error.code, ErrorCode::NoSuchMacro);
    assert_eq!(error.krate.as_deref(), Some("hello_derive"));
    assert_eq!(error.macro_name.as_deref(), Some("Nope"));
}

#[test]
fn a_file_that_is_not_a_proc_macro_crate_is_refused() {
    // SAFETY: the file is built by this test from this repository's source.
    let error = unsafe { ProcMacroCrate::load(common::not_a_proc_macro_crate()) }.expect_err("a cdylib declares no macros");
    assert_eq!(error.code, ErrorCode::NotAProcMacroCrate);
    assert!(error.message.contains("proc-macro"), "{}", error.message);
}

#[test]
fn a_missing_dylib_is_a_load_refusal_naming_the_path() {
    // SAFETY: no dylib is loaded: the path does not exist, which is the point.
    let error = unsafe { ProcMacroCrate::load(std::path::Path::new("/nonexistent/libnope.so")) }.expect_err("no file");
    assert_eq!(error.code, ErrorCode::Io);
    assert!(error.message.contains("/nonexistent/libnope.so"), "{}", error.message);
}

#[test]
fn the_process_transport_answers_like_the_library() {
    // SAFETY: the fixture is built by this test; the child process is the host this
    // workspace just built, and it is the process designed to run the dylib.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let expected = krate.expand_derive("Greeting", "struct Greeter;").expect("in-process expansion");

    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let mut host = HostProcess::spawn(&binary).expect("the host starts");
    let listed = host.request(&Request::list(common::fixture())).expect("the host lists");
    assert!(listed.ok, "{:?}", listed.error);
    assert!(listed.macros.iter().any(|(name, kind)| name == "Greeting" && *kind == MacroKind::Derive));
    assert!(listed.peak_vm_hwm_kb.is_some(), "the host reports its own peak");

    let actual = host.expand_derive(common::fixture(), "Greeting", "struct Greeter;").expect("the host expands");
    assert_eq!(actual, expected, "the two transports answer the same tokens");
}

#[test]
fn the_process_transport_reports_a_panic_as_a_coded_refusal() {
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let mut host = HostProcess::spawn(&binary).expect("the host starts");
    let error = host
        .expand_derive(common::fixture(), "Panicky", "struct Greeter;")
        .expect_err("the macro panics");
    assert_eq!(error.code, ErrorCode::Panicked);
    assert_eq!(error.macro_name.as_deref(), Some("Panicky"));
    // The host survives a panicking macro: the next request is answered.
    let tokens = host.expand_derive(common::fixture(), "Greeting", "struct Greeter;").expect("the host is alive");
    assert!(tokens.contains("hello from Greeter"), "{tokens}");
}

/// `measure` gates the artifact on its exit status, so a stage that could not do
/// its work must not exit 0. A dylib that will not load is the repro: the reading
/// is still printed (so a failure is diagnosable), `expansions` is 0, an `error`
/// names the load, and the status is non-zero.
#[test]
fn a_measure_stage_that_expanded_nothing_exits_non_zero() {
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let output = std::process::Command::new(&binary)
        .args(["measure", "--stage", "expand", "--dylib", "/nonexistent/libnope.so"])
        .output()
        .expect("the host runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let reading = busty_macro_host::json::parse_object(stdout.trim()).expect("the reading is still printed");
    assert_eq!(busty_macro_host::json::field(&reading, "expansions"), Some("0"));
    assert!(busty_macro_host::json::field(&reading, "error").is_some(), "{stdout}");
    assert!(!output.status.success(), "a zero-expansion stage exited 0: {stdout}");
}
