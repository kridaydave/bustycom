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

/// **A function's `#[target_feature]` is honoured, and said out loud.**
///
/// `memchr` gates its vector arms with `#[target_feature(enable = "sse2", enable =
/// "avx2")]` on an `unsafe fn`, and the crate could not compile while the attribute
/// was refused by name. This build's backend emits baseline instructions and lowers
/// the intrinsics those features gate to lane arithmetic over the value's halves, so
/// the attribute enables nothing — accepted with a warning that says exactly that,
/// rather than silently dropped. The warning is asserted: silence here would let a
/// reader read "the vector path ran" into the result.
#[test]
fn a_target_feature_on_a_function_is_accepted_and_named() {
    let dir = scratch("target-feature-fn");
    std::fs::write(
        dir.join("lib.rs"),
        "#[target_feature(enable = \"sse2\", enable = \"avx2\")]\n\
         pub unsafe fn fast(n: u8) -> u8 {\n\
         \x20   n.wrapping_add(1)\n\
         }\n",
    )
    .expect("the crate");
    let (code, stderr) = compile(&dir);
    assert_eq!(code, Some(0), "#[target_feature] on a function must compile:\n{stderr}");
    assert!(
        // The diagnostic printer spaces an attribute's argument tokens, so the
        // term is matched on its name and its parentheses rather than on a spelling.
        stderr.contains("on a function `fast`") && stderr.contains("#[target_feature(") && stderr.contains("emits baseline instructions"),
        "the acceptance says what it did not apply:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// And on anything that is not a function it is still refused, by shape: a `static`
/// has no instructions to enable, and rustc refuses one too.
#[test]
fn a_target_feature_on_a_static_is_refused_by_shape() {
    let dir = scratch("target-feature-static");
    std::fs::write(
        dir.join("lib.rs"),
        "#[target_feature(enable = \"avx2\")]\n\
         pub static X: u8 = 1;\n",
    )
    .expect("the crate");
    let (code, stderr) = compile(&dir);
    assert_eq!(code, Some(1), "a `#[target_feature]` on a static must refuse:\n{stderr}");
    assert!(
        stderr.contains("BUSTY002") && stderr.contains("not a function"),
        "the refusal names the shape it met:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
