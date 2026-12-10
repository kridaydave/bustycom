//! End-to-end checks of the persistent assembler helper against the real
//! `busty-asm` binary (`CARGO_BIN_EXE_busty-asm`). These are the failure paths the
//! parent must get right — a helper that dies, and the happy path that reuses one
//! process across modules — because a wrong answer here is a silently truncated
//! object, which the compiler would link into a broken program.
#![cfg(feature = "llvm")]

use std::time::Duration;

use busty_codegen::helper::HelperAssembler;

const TRIPLE: &str = "x86_64-unknown-linux-gnu";
const MODULE: &str = "target triple = \"x86_64-unknown-linux-gnu\"\n\n\
define i32 @busty_probe() {\nentry:\n  ret i32 7\n}\n";

#[test]
fn one_helper_assembles_several_modules_in_one_process() {
    let bin = env!("CARGO_BIN_EXE_busty-asm");
    let mut helper =
        HelperAssembler::start_program(bin.into(), TRIPLE, 0, Duration::from_secs(60)).unwrap();
    let first = helper.assemble(MODULE).unwrap();
    let second = helper.assemble(MODULE).unwrap();
    assert!(!first.is_empty(), "the helper returned an empty object");
    assert_eq!(first, second, "the same module must lower to the same bytes on reuse");
}

#[test]
fn a_helper_that_exits_between_modules_is_a_loud_error() {
    // `/bin/true` ignores its stdin and exits at once: either the parent sees it go
    // before the write (and restarts once, then fails) or the write/read hits a
    // closed pipe. Both must be an error, never an empty object.
    let Ok(mut helper) =
        HelperAssembler::start_program("/bin/true".into(), TRIPLE, 0, Duration::from_secs(5))
    else {
        return; // no /bin/true on this host; nothing to assert
    };
    let err = helper.assemble(MODULE).unwrap_err();
    assert!(
        err.contains("assembler helper"),
        "expected a helper error, got: {err}"
    );
}

#[test]
fn a_bad_module_is_reported_and_the_helper_survives_it() {
    let bin = env!("CARGO_BIN_EXE_busty-asm");
    let mut helper =
        HelperAssembler::start_program(bin.into(), TRIPLE, 0, Duration::from_secs(60)).unwrap();
    let err = helper.assemble("this is not LLVM IR at all\n").unwrap_err();
    assert!(!err.is_empty(), "an invalid module must produce a diagnostic");
    // The helper must still serve the next module after refusing one.
    let ok = helper.assemble(MODULE).unwrap();
    assert!(!ok.is_empty());
}
