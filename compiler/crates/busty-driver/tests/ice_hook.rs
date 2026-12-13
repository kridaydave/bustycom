//! The ICE hook: a panic exits 101 with both streams flushed, whatever the panic
//! strategy of the binary it runs in.
//!
//! This is what makes `panic = "abort"` acceptable for the shipped compiler. An
//! aborting panic would otherwise exit 134 (a signal) and drop whatever the
//! compiler had buffered — a piped `--print` block among it. The child here is
//! this test binary re-executed with a marker in its environment: it arms the
//! hook, buffers a line with no newline, panics on a worker thread the way the
//! compiler's own worker does, and the parent reads the exit status and both
//! streams back. The release binary's own abort path is exercised by every test
//! that runs `bustc`, which `cargo test --release` builds with `panic = "abort"`.

use std::io::Read;
use std::process::{Command, Stdio};

const PROBE: &str = "busty-ice-hook-probe";

#[test]
fn a_panic_exits_101_with_the_buffered_line_flushed() {
    if std::env::var_os("BUSTY_ICE_HOOK_CHILD").is_some() {
        child();
        unreachable!("the hook exits inside the child");
    }
    let mut child = Command::new(std::env::current_exe().expect("the test binary's own path"))
        .args(["--exact", "a_panic_exits_101_with_the_buffered_line_flushed", "--nocapture"])
        .env("BUSTY_ICE_HOOK_CHILD", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the test binary runs as a child");
    let mut stdout = String::new();
    let mut stderr = String::new();
    child.stdout.take().expect("piped").read_to_string(&mut stdout).expect("the child's stdout");
    child.stderr.take().expect("piped").read_to_string(&mut stderr).expect("the child's stderr");
    let status = child.wait().expect("the child exits");

    assert_eq!(status.code(), Some(101), "a panic exits as rustc's ICE, not as a signal: {status:?}");
    assert!(
        stdout.contains(PROBE),
        "the line buffered before the panic never reached the pipe: {stdout:?}"
    );
    // The previous hook still prints, so a reader sees the same line a panic has
    // always printed here.
    assert!(stderr.contains("panicked at"), "the default hook's line is gone: {stderr:?}");
    assert!(stderr.contains("probe panic"), "the panic's message is gone: {stderr:?}");
    // Nothing after the panic ran: the hook exits rather than unwinding or
    // aborting, so the guard below never gets to write its line.
    assert!(!stdout.contains("after-the-panic"), "the process kept running after the panic");
}

fn child() {
    use std::io::Write;

    busty_driver::install_ice_hook();
    // No newline: this stays in stdout's buffer until the hook flushes it.
    print!("{PROBE}");
    struct After;
    impl Drop for After {
        fn drop(&mut self) {
            // Reached by an unwind, never by the hook's exit.
            let _ = std::io::stdout().write_all(b"after-the-panic");
        }
    }
    let _guard = After;
    std::thread::Builder::new()
        .name("bustc".to_owned())
        .spawn(|| panic!("probe panic"))
        .expect("the worker starts")
        .join()
        .expect_err("the worker panicked");
}
