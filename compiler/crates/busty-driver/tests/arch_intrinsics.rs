//! `core::arch::x86_64`: what the lowering accepts, pinned at the process boundary.
//!
//! The corpus covers the eighteen lowered operations and the refusals around them
//! from source; this file covers the one shape the corpus cannot hold, because it
//! is a program rustc *rejects* and this build currently takes: a lowered
//! intrinsic called outside an `unsafe` block. A `pass` case compares against
//! rustc and rustc answers `E0133`, so the acceptance has no corpus row — and an
//! acceptance with no test is the one that quietly becomes a contract.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-arch-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// `(exit code, stderr)` for one crate compiled as a library: no object written,
/// human-readable diagnostics, whatever the compiler decided.
fn compile(dir: &PathBuf) -> (Option<i32>, String) {
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let output = Command::new(bustc())
        .args(["--crate-name", "arch", "--edition=2021", "--crate-type", "lib", "--emit=metadata"])
        .arg("--out-dir")
        .arg(&out)
        .arg(dir.join("lib.rs"))
        .output()
        .expect("bustc runs");
    (output.status.code(), String::from_utf8_lossy(&output.stderr).into_owned())
}

/// **TBE-421: this acceptance is a defect, pinned so it cannot move silently.**
///
/// Every other `unsafe fn` in this build is `E0133` at the call — the user's own,
/// methods, `from_utf8_unchecked`, `unreachable_unchecked`, a raw dereference.
/// The eighteen intrinsics `core::arch::x86_64` lowered are the exception: the
/// signature says `unsafe fn` and the call site does not enforce it, so this
/// program compiles here where rustc answers
/// `error[E0133]: call to function '_mm_add_epi64' with '#[target_feature]' is unsafe`.
///
/// When TBE-421's fix lands, this test must **fail**, and the answer is to replace
/// it with a refusal case — not to relax the assertion.
#[test]
fn an_arch_intrinsic_called_without_unsafe_is_accepted_tbe_421() {
    let dir = scratch("no-unsafe");
    std::fs::write(
        dir.join("lib.rs"),
        "use core::arch::x86_64::{_mm_add_epi64, _mm_setzero_si128};\n\n\
         pub fn sum() -> i64 {\n\
         \x20   let a = unsafe { _mm_setzero_si128() };\n\
         \x20   let b = _mm_add_epi64(a, a);\n\
         \x20   unsafe { core::arch::x86_64::_mm_cvtsi128_si64(b) }\n\
         }\n",
    )
    .expect("the crate");
    let (code, stderr) = compile(&dir);
    assert_eq!(
        code,
        Some(0),
        "TBE-421 is open: an intrinsic call outside `unsafe` is accepted here. If this now refuses, \
         the fix landed — replace this test with a refusal case:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
