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

/// **TBE-421, closed: an intrinsic call outside `unsafe` is now `E0133`.**
///
/// This test used to pin the opposite — the eighteen `core::arch::x86_64`
/// intrinsics this build lowers were the one `unsafe fn` family whose call site
/// did not enforce `unsafe`, so a program rustc rejects compiled here. Its own
/// instruction was that the fix would make it fail and that the answer is a
/// refusal case rather than a relaxed assertion; the bare-name call path in
/// `check_call` was the missing question, and this is that refusal.
///
/// The second half is the licence, not the switch: the same call written inside
/// an `unsafe` block must still compile, so a build that refused the intrinsic
/// outright fails here.
#[test]
fn an_arch_intrinsic_called_without_unsafe_is_refused_tbe_421() {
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
        Some(1),
        "an intrinsic call outside `unsafe` must be `E0133`, as rustc's is:\n{stderr}"
    );
    assert!(stderr.contains("E0133"), "the refusal codes the unsafe call: {stderr}");
    assert!(stderr.contains("_mm_add_epi64"), "the refusal names the intrinsic: {stderr}");

    let licensed = scratch("with-unsafe");
    std::fs::write(
        licensed.join("lib.rs"),
        "use core::arch::x86_64::{_mm_add_epi64, _mm_setzero_si128};\n\n\
         pub fn sum() -> i64 {\n\
         \x20   let a = unsafe { _mm_setzero_si128() };\n\
         \x20   let b = unsafe { _mm_add_epi64(a, a) };\n\
         \x20   unsafe { core::arch::x86_64::_mm_cvtsi128_si64(b) }\n\
         }\n",
    )
    .expect("the crate");
    let (code, stderr) = compile(&licensed);
    assert_eq!(code, Some(0), "the same call inside `unsafe` must compile:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&licensed);
}
