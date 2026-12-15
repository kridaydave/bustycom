//! The host against real, rustc-built dylibs: one working derive, and each named
//! failure mode as a coded refusal rather than a crash.

mod common;

use busty_macro_host::process::{HostProcess, Request};
use busty_macro_host::{
    crate_name_in_file, find_prefixed_in_file, ErrorCode, MacroKind, ProcMacroCrate, DECLS_SYMBOL_PREFIX,
};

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
    // The scan reads the dylib through a fixed window rather than into a buffer,
    // so this is the same path `load` takes.
    let symbol = find_prefixed_in_file(common::fixture(), DECLS_SYMBOL_PREFIX)
        .expect("the fixture dylib reads")
        .expect("a declarations symbol");
    assert!(symbol.starts_with("__rustc_proc_macro_decls_"), "{symbol}");
    assert!(symbol.ends_with("__"), "{symbol}");
    assert_eq!(crate_name_in_file(common::fixture()).expect("the fixture dylib reads"), "hello_derive");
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
fn every_quoted_literal_kind_survives_a_derives_input() {
    // SAFETY: the fixture is built by this test; expanding it runs this repository's
    // own code in the test process.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    // A literal of each form, in an item the compiler would refuse to *compile* (a
    // struct with fields) but which the bridge must carry: the macro prints what it
    // read, so the text is the evidence that every kind was spliced, not dropped.
    let input = "struct S { a: \"hi\", b: b\"hi\", c: c\"hi\", d: b'h', e: 'h', f: r#\"hi\"#, g: r##\"hi\"## }";
    let tokens = krate.expand_derive("Literals", input).expect("the derive reads its input");
    // The derive prints the literals' text *inside* a string literal, so each
    // quote in the token text is escaped.
    for expected in ["\\\"hi\\\"", "b\\\"hi\\\"", "c\\\"hi\\\"", "b'h'", "'h'", "r#\\\"hi\\\"#", "r##\\\"hi\\\"##"] {
        assert!(tokens.contains(expected), "`{expected}` did not survive the input round trip: {tokens}");
    }
}

#[test]
fn escaped_literals_survive_a_derives_input() {
    // SAFETY: the fixture is built by this test; expanding it runs this repository's
    // own code in the test process.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    // Escapes are where the input direction can lose text: the literal's source
    // spelling has to cross the bridge unchanged, not be decoded and re-escaped.
    // The field syntax is not a type, which the compiler would refuse to compile and
    // the bridge must carry anyway — the same shape the test above uses.
    let literals = [
        "\"a\\tb\"",
        "\"a\\\\b\"",
        "b\"\\x00\"",
        "'\\u{1f600}'",
        "r#\"a \"quote\"\"#",
        "r##\"has # and a \"quote\" inside\"##",
        "\"a\\\"nested\\\" b\"",
    ];
    let fields = literals
        .iter()
        .enumerate()
        .map(|(index, literal)| format!("f{index}: {literal}"))
        .collect::<Vec<_>>()
        .join(", ");
    let input = format!("struct S {{ {fields} }}");
    let tokens = krate.expand_derive("Literals", &input).expect("the derive reads its input");
    // `Literals` prints the concatenated literal text through `{:?}`, so the
    // expected token text is the debug form of the spellings above. A literal that
    // arrived decoded (`a<TAB>b`) or re-spelled fails here.
    let expected = format!("{:?}", literals.join(" | "));
    assert!(tokens.contains(&expected), "an escaped literal was re-spelled in the input direction: {tokens}");
}

#[test]
fn every_quoted_literal_kind_parses_from_its_source_text() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    // `Literal::from_str` crosses the same splice table (`literal_from_str`); a
    // wrong index there makes each quoted form a `LexError` inside the macro.
    let tokens = krate.expand_derive("Quoted", "struct Greeter;").expect("every literal parses");
    for expected in [
        "\\\"hi\\\"",
        "b\\\"hi\\\"",
        "c\\\"hi\\\"",
        "b'h'",
        "'h'",
        "r\\\"hi\\\"",
        "r#\\\"hi\\\"#",
        "br\\\"hi\\\"",
        "br#\\\"hi\\\"#",
        "cr\\\"hi\\\"",
        "cr#\\\"hi\\\"#",
    ] {
        assert!(tokens.contains(expected), "`{expected}` did not parse from its source text: {tokens}");
    }
}

#[test]
fn an_error_diagnostic_is_a_coded_refusal_naming_the_macro() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::fixture()) }.expect("the fixture loads");
    let error = krate.expand_derive("Yeller", "struct Greeter;").expect_err("the macro emits an error");
    assert_eq!(error.code, ErrorCode::MacroDiagnostic);
    assert_eq!(error.macro_name.as_deref(), Some("Yeller"));
    assert_eq!(error.krate.as_deref(), Some("hello_derive"));
    assert!(error.message.contains("the Yeller derive refuses this struct"), "{}", error.message);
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
fn an_expansion_that_completed_on_a_refused_api_is_still_refused() {
    // SAFETY: as above.
    let krate = unsafe { ProcMacroCrate::load(common::completes_fixture()) }.expect("the fixture loads");
    let error = krate
        .expand_derive("Completes", "struct Greeter;")
        .expect_err("the marker outranks the tokens the macro went on to return");
    assert_eq!(error.code, ErrorCode::ApiNotImplemented);
    assert!(error.message.contains("a non-ASCII identifier"), "{}", error.message);
    assert_eq!(error.macro_name.as_deref(), Some("Completes"));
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
    // The dylib could not come off the disk: the machine, not the crate, which the
    // driver reports as `BUSTY006` and exits 2 for.
    assert_eq!(error.code, ErrorCode::HostFailure);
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
    // The matched arm of the identifier: this host is this compiler's release, and
    // it says so in the answer that was accepted.
    assert_eq!(
        listed.protocol.as_deref(),
        Some(busty_macro_host::process::identity()),
        "the host did not name this compiler's release"
    );
    assert!(listed.macros.iter().any(|(name, kind)| name == "Greeting" && *kind == MacroKind::Derive));
    assert!(listed.peak_vm_hwm_kb.is_some(), "the host reports its own peak");

    let actual = host.expand_derive(common::fixture(), "Greeting", "struct Greeter;").expect("the host expands");
    assert_eq!(actual, expected, "the two transports answer the same tokens");
}

#[test]
fn a_half_written_stdout_line_does_not_eat_the_answer() {
    // The host frames its answer behind a record separator, so a macro that flushes
    // a line with no newline cannot glue its text onto the answer: read as one line,
    // the client used to skip it and then wait for an answer that had already been
    // written.
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let mut host = HostProcess::spawn(&binary).expect("the host starts");
    let tokens = host
        .expand_derive(common::fixture(), "Partial", "struct Greeter;")
        .expect("a partial line does not stop the answer");
    assert!(tokens.contains("hello from Partial"), "{tokens}");
}

#[test]
fn a_macro_that_floods_the_pipe_is_refused_under_its_own_code() {
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let mut host = HostProcess::spawn(&binary).expect("the host starts");
    let error = host
        .expand_derive(common::fixture(), "Flood", "struct Greeter;")
        .expect_err("the client stops reading");
    assert_eq!(error.code, ErrorCode::Flooded, "{}", error.message);
    assert!(error.message.contains("wrote more than"), "{}", error.message);
    // The host was killed rather than left with an answer queued for the request
    // whose answer the client gave up on: the next request finds a dead pipe.
    let next = host.expand_derive(common::fixture(), "Greeting", "struct Greeter;");
    assert!(next.is_err(), "a refused host was reused");
}

#[test]
fn a_newline_free_blob_past_the_byte_cap_is_refused() {
    // `Flood` writes lines, so the line count stops it. This fixture never ends a
    // line: without the byte cap the client's buffer grows until the compiler dies.
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let mut host = HostProcess::spawn(&binary).expect("the host starts");
    let error = host
        .expand_derive(common::fixture(), "Blob", "struct Greeter;")
        .expect_err("the client stops buffering");
    assert_eq!(error.code, ErrorCode::Flooded, "{}", error.message);
    assert!(error.message.contains("bytes"), "{}", error.message);
    assert!(error.message.contains("without a newline"), "{}", error.message);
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

/// One line of the process protocol, written and its answer read back.
///
/// The tests below drive the host as the compiler does — one request line, one
/// answer behind the record separator — because the identifier is a property of
/// that line and not of any function one end calls.
fn exchange(
    stdin: &mut impl std::io::Write,
    stdout: &mut impl std::io::BufRead,
    request: &str,
    seq: u64,
) -> busty_macro_host::process::Response {
    writeln!(stdin, "{request}").expect("the request line is written");
    stdin.flush().expect("the request line is flushed");
    let mut line = String::new();
    stdout.read_line(&mut line).expect("an answer line");
    busty_macro_host::process::Response::parse_for(line.trim_end(), seq)
        .unwrap_or_else(|| panic!("no answer to request {seq} in {line:?}"))
}

/// An executable file that speaks one answer and stops: a host from another
/// release, as far as the client can tell.
#[cfg(unix)]
fn stub_host(name: &str, answer: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("busty-macro-host-tests-stub-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let path = dir.join(name);
    // The answer is framed the way the host frames it: a record separator, then
    // one line of the object. `printf` writes the escape, the shell writes nothing
    // else, and the client's framing rules are the ones being tested.
    std::fs::write(&path, format!("#!/bin/sh\nread line\nprintf '{}\\n'\n", answer))
        .expect("the stub script");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("the stub is executable");
    path
}

#[test]
fn a_request_from_another_release_is_refused_before_the_dylib_is_opened() {
    use busty_macro_host::process::{identity, Response, RECORD_SEPARATOR};
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    // The path is a file that is not a proc-macro crate, so the *only* way this
    // request can be refused under `host/not-a-proc-macro-crate` is for the loader
    // to have run. Which code comes back is therefore the evidence about order.
    let plain = std::env::temp_dir().join(format!("busty-macro-host-tests-plain-{}", std::process::id()));
    std::fs::create_dir_all(&plain).expect("a scratch directory");
    let not_a_dylib = plain.join("plain.bin");
    std::fs::write(&not_a_dylib, b"not a dylib, and not a proc-macro crate\0").expect("the scratch file");

    let mut child = std::process::Command::new(&binary)
        .arg("serve")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the host starts");
    let mut stdin = child.stdin.take().expect("a piped stdin");
    let mut stdout = std::io::BufReader::new(child.stdout.take().expect("a piped stdout"));

    let foreign = "busty-macro-host 0.0.1 protocol 1 rustc 0.0.1";
    let request = format!(
        "{{\"seq\":1,\"protocol\":\"{foreign}\",\"op\":\"derive\",\"dylib\":\"{}\",\"name\":\"Greeting\",\
         \"input\":\"struct Greeter;\"}}",
        not_a_dylib.display()
    );
    let refused = exchange(&mut stdin, &mut stdout, &request, 1);
    assert!(!refused.ok, "a request from another release was served: {refused:?}");
    let error = refused.error.expect("a refusal");
    assert_eq!(error.code, ErrorCode::ProtocolMismatch, "{}", error.message);
    assert!(error.message.contains(foreign), "the refusal does not name the client's release: {}", error.message);
    assert!(error.message.contains(identity()), "the refusal does not name this host: {}", error.message);
    assert!(
        error.message.contains(busty_macro_host::process::ONE_RELEASE),
        "the refusal does not state the contract: {}",
        error.message
    );

    // The same file, named by a request that speaks this release: the loader runs
    // and refuses it as what it is. Without this half, the assertion above would
    // pass on a host that refused everything.
    let request = format!(
        "{{\"seq\":2,\"protocol\":\"{}\",\"op\":\"derive\",\"dylib\":\"{}\",\"name\":\"Greeting\",\
         \"input\":\"struct Greeter;\"}}",
        identity(),
        not_a_dylib.display()
    );
    let loaded = exchange(&mut stdin, &mut stdout, &request, 2);
    assert!(!loaded.ok);
    assert_eq!(
        loaded.error.as_ref().expect("a refusal").code,
        ErrorCode::NotAProcMacroCrate,
        "the loader did not run for a request that agreed: {loaded:?}"
    );
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(RECORD_SEPARATOR, '\u{1e}');
    assert!(Response::parse_for(&format!("{RECORD_SEPARATOR}{{\"seq\":9,\"ok\":true}}"), 9).is_some());
}

#[test]
fn a_request_from_a_client_that_names_no_release_is_refused() {
    let binary = std::path::PathBuf::from(env!("CARGO_BIN_EXE_busty-macro-host"));
    let mut child = std::process::Command::new(&binary)
        .arg("serve")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the host starts");
    let mut stdin = child.stdin.take().expect("a piped stdin");
    let mut stdout = std::io::BufReader::new(child.stdout.take().expect("a piped stdout"));
    let request = "{\"seq\":1,\"op\":\"list\",\"dylib\":\"/nonexistent/libnope.so\"}";
    let refused = exchange(&mut stdin, &mut stdout, request, 1);
    let error = refused.error.expect("a refusal");
    assert_eq!(error.code, ErrorCode::ProtocolMismatch, "{}", error.message);
    assert!(error.message.contains("sent no release identifier"), "{}", error.message);
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
#[test]
fn an_answer_from_a_host_of_another_release_is_refused() {
    // A host from another release is a different *build* of this binary, and this
    // test cannot start a second build of itself. The foreign end is therefore a
    // script that speaks the one-line protocol and claims another identifier: the
    // refusal under test is the client's, which is the side that has to catch a
    // stale `busty-macro-host` left beside a newer `bustc`.
    let foreign = "busty-macro-host 0.0.1 protocol 1 rustc 0.0.1";
    let stub = stub_host(
        "other-release.sh",
        &format!(
            "\\036{{\"seq\":1,\"ok\":true,\"protocol\":\"{foreign}\",\"macros\":\"derive:Greeting\"}}"
        ),
    );
    let mut host = HostProcess::spawn(&stub).expect("the stub starts");
    let error = host.request(&Request::list(common::fixture())).expect_err("another release is not this one");
    assert_eq!(error.code, ErrorCode::ProtocolMismatch, "{}", error.message);
    assert!(error.message.contains(foreign), "{}", error.message);
    assert!(
        error.message.contains(busty_macro_host::process::identity()),
        "the refusal does not name this compiler: {}",
        error.message
    );
    assert!(error.message.contains(stub.to_string_lossy().as_ref()), "{}", error.message);
}

#[cfg(unix)]
#[test]
fn an_answer_from_a_host_that_names_no_release_is_refused() {
    // The failure this covers is a host binary from before the identifier existed:
    // it answers correctly and there is nothing in the answer to place it by.
    let stub = stub_host("silent.sh", "\\036{\"seq\":1,\"ok\":true,\"macros\":\"derive:Greeting\"}");
    let mut host = HostProcess::spawn(&stub).expect("the stub starts");
    let error = host.request(&Request::list(common::fixture())).expect_err("an unplaced host is not trusted");
    assert_eq!(error.code, ErrorCode::ProtocolMismatch, "{}", error.message);
    assert!(error.message.contains("answered without a release identifier"), "{}", error.message);
}
