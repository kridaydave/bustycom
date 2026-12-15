//! Two answers the unwind markers give today that rustc does not, asserted in
//! both directions so the gap is a tracked claim instead of a silence.
//!
//! `core::panic::{UnwindSafe, RefUnwindSafe}` were declared for proc-macro2
//! (`conformance/corpus/items/core_panic_unwind_markers.rs`), as names a crate
//! writes rather than as the auto traits rustc has. Two divergences follow, and
//! neither can live in the differential corpus, whose programs both arms must
//! agree on: a program rustc refuses has no reference stdout for `corpus_diff`
//! to compare against. So they are here.
//!
//! 1. **`catch_unwind` does not require `UnwindSafe` of its closure.** The call
//!    is special-cased in `crates/busty-typeck/src/lib.rs` and the closure is
//!    checked with no bound at all, so a closure holding `&mut x` is accepted
//!    here and is `E0277` on rustc — the one place the trait exists to guard.
//! 2. **A written bound refuses where rustc accepts.** With no blanket impls, a
//!    type satisfies the markers only by an explicit `impl`, so `u8: UnwindSafe`
//!    is `E0277` here and is satisfied on rustc. That is a wrong answer in the
//!    safe direction — the program is refused, not miscompiled — and it is the
//!    price of refusing to declare a blanket `impl<T> UnwindSafe for T`, which
//!    would satisfy every bound while `catch_unwind(&mut x)` kept compiling.
//!
//! **When one of these flips, promote it — do not delete it.** The structural
//! auto trait (satisfied by primitives, by `&T` but not `&mut T`/`UnsafeCell`, by
//! an ADT whose fields all are, and by a closure whose every capture is, with
//! `catch_unwind` then requiring `F: UnwindSafe`) closes both at once. On that
//! day the first test becomes "bustc refuses with `E0277` naming `&mut u32`, as
//! rustc does" and the second becomes "bustc prints `true`, as rustc does"; the
//! assertion that moves is named by the failure, because each test states both
//! arms and says which one it is reading.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// A directory of this test's own: the pid and the test's name.
///
/// The name alone is not enough. Two tests in one process share a pid, so the name
/// separates them; two *processes* share `/tmp`, and every worktree on this box
/// runs its own `cargo test` against the same one — the second copy's
/// `remove_dir_all` lands in the middle of the first's link, and `rust-lld` answers
/// `cannot open /tmp/bustc-unwind-gap-<name>/rustc.….rcgu.o`, which reads as a
/// compiler defect in whichever copy lost.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-unwind-gap-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Write the program and compile it with one compiler. `rustc` is the literal
/// binary name — never `$RUSTC`, which the gates set to `bustc`.
fn compile(compiler: &Path, dir: &Path, binary: &str) -> Output {
    Command::new(compiler)
        .arg("--edition")
        .arg("2021")
        .arg(dir.join("main.rs"))
        .arg("-o")
        .arg(dir.join(binary))
        .output()
        .unwrap_or_else(|e| panic!("{} on {}: {e}", compiler.display(), dir.display()))
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `catch_unwind`'s closure bound, which this build does not apply.
///
/// rustc refuses the closure because it captures `&mut x`; this build runs it and
/// prints `true 2`. The assertion is written against the behaviour that exists, so
/// a build that starts refusing fails here with the sentence that says to promote
/// it.
#[test]
fn catch_unwind_accepts_a_mut_capture_where_rustc_refuses() {
    let dir = scratch("catch-unwind");
    std::fs::write(
        dir.join("main.rs"),
        "fn main() {\n    let mut x = 1u32;\n    let r = std::panic::catch_unwind(|| { x += 1; x });\n    println!(\"{} {}\", r.is_ok(), x);\n}\n",
    )
    .expect("the program is written");

    let ours = compile(&bustc(), &dir, "bustc.out");
    assert!(
        ours.status.success(),
        "this build now refuses `catch_unwind` over a `&mut` capture — if that is the structural auto trait \
         landing, promote this test to a refusal assertion with `E0277` naming `&mut u32`, do not delete it.\n{}",
        stderr(&ours)
    );
    let run = Command::new(dir.join("bustc.out")).output().expect("the binary runs");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "true 2\n",
        "this build accepts the closure and runs it; a different answer means the lowering moved"
    );

    let reference = compile(Path::new("rustc"), &dir, "rustc.out");
    assert!(
        !reference.status.success() && stderr(&reference).contains("E0277"),
        "rustc accepts `catch_unwind` over a `&mut` capture: the reference arm no longer shows the gap this \
         test records.\n{}",
        stderr(&reference)
    );
    assert!(
        stderr(&reference).contains("may not be safely transferred across an unwind boundary"),
        "rustc's refusal no longer names the unwind boundary, so the gap is a different one than recorded:\n{}",
        stderr(&reference)
    );
}

/// A bound a crate writes, which this build answers with a refusal.
///
/// `u8: UnwindSafe` holds on rustc and not here, because the markers carry no
/// blanket impls. This is the safe direction and it is still a divergence, so it
/// is asserted rather than left to a reviewer to notice.
#[test]
fn a_primitive_bound_is_refused_where_rustc_accepts() {
    let dir = scratch("primitive-bound");
    std::fs::write(
        dir.join("main.rs"),
        "use std::panic::UnwindSafe;\n\nfn assert_safe<T: UnwindSafe>(_v: T) -> bool {\n    true\n}\n\nfn main() {\n    println!(\"{}\", assert_safe(1u8));\n}\n",
    )
    .expect("the program is written");

    let ours = compile(&bustc(), &dir, "bustc.out");
    assert!(
        !ours.status.success(),
        "this build now satisfies `u8: UnwindSafe` — if that is the structural auto trait landing, promote \
         this test to `bustc prints true`, as rustc does, do not delete it"
    );
    assert!(
        stderr(&ours).contains("the trait bound `u8: UnwindSafe` is not satisfied"),
        "the refusal no longer names the bound, so this test would not say what to promote:\n{}",
        stderr(&ours)
    );

    let reference = compile(Path::new("rustc"), &dir, "rustc.out");
    assert!(
        reference.status.success(),
        "rustc now refuses `u8: UnwindSafe` too, so this is no longer a divergence and the test's premise \
         is gone:\n{}",
        stderr(&reference)
    );
    let run = Command::new(dir.join("rustc.out")).output().expect("the binary runs");
    assert_eq!(String::from_utf8_lossy(&run.stdout), "true\n");
}
