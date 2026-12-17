//! An integer division checks its divisor, as rustc's does in every profile.
//!
//! The machine instruction this build used to emit alone is undefined behaviour
//! on a zero divisor: `idiv` raises `SIGFPE` at run time, and when the zero is
//! provable the emitted code reaches a `ud2` instead. Either way the process died
//! on a signal, with no frame and never rustc's 101 — so a program that rustc
//! runs to a panic here crashed like a second bug on the way out.
//!
//! The quotient and the remainder are one check, the signed and the unsigned
//! widths are one check, and the float division is not a check at all: `1.0 / 0.0`
//! is `inf` in rustc and must stay `inf` here. `MIN / -1`, which no machine can
//! compute either, is this build's wrapping arithmetic rather than a panic, and
//! the last test is what says so.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-divide-by-zero-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(dir: &Path, name: &str, source: &str) -> Output {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("the program is written out");
    // Run from the case's own directory, as `assert_message_formats.rs` does: the
    // build writes its per-item objects under the working directory, and two
    // tests sharing one would link each other's objects.
    Command::new(env!("CARGO_BIN_EXE_bustc"))
        .current_dir(dir)
        .arg("--edition")
        .arg("2021")
        .arg(&path)
        .arg("-o")
        .arg(dir.join(format!("{name}.out")))
        .output()
        .expect("this compiler runs")
}

/// Compile and run one program, insisting it compiled and that it ended on an
/// exit code rather than a signal.
fn run_program(name: &str, source: &str) -> (String, i32, String) {
    let dir = scratch(name);
    let built = build(&dir, &format!("{name}.rs"), source);
    assert!(built.status.success(), "{name} compiles: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join(format!("{name}.rs.out"))).output().expect("the program runs");
    let code = ran
        .status
        .code()
        .unwrap_or_else(|| panic!("{name} ended on a signal rather than a status"));
    (
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        code,
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

/// The divisor is zero only at run time, so nothing here is the compiler's
/// `unconditional_panic` lint: the check is a run-time one.
const DIV_ZERO: &str = r#"
fn main() {
    println!("before");
    let mut i = 0;
    while i < 1 {
        let b = i;
        println!("{}", 1 / b);
        i = i + 1;
    }
}
"#;

#[test]
fn a_signed_division_by_zero_panics_and_exits_101() {
    let (stdout, code, stderr) = run_program("i32-div", DIV_ZERO);
    assert_eq!(stdout, "before\n", "the program ends at the division");
    assert_eq!(code, 101, "rustc's panic status: {stderr}");
    assert!(stderr.contains("attempt to divide by zero"), "rustc's message: {stderr}");
}

#[test]
fn a_remainder_by_zero_panics_and_exits_101() {
    let source = DIV_ZERO.replace("1 / b", "7 % b");
    let (stdout, code, stderr) = run_program("i32-rem", &source);
    assert_eq!(stdout, "before\n");
    assert_eq!(code, 101, "rustc's panic status: {stderr}");
    assert!(
        stderr.contains("attempt to calculate the remainder with a divisor of zero"),
        "rustc's message: {stderr}"
    );
}

#[test]
fn an_unsigned_division_by_zero_panics_and_exits_101() {
    let source = DIV_ZERO.replace("let mut i = 0;", "let mut i = 0u64;").replace("1 / b", "1u64 / b");
    let (stdout, code, stderr) = run_program("u64-div", &source);
    assert_eq!(stdout, "before\n");
    assert_eq!(code, 101, "the unsigned width takes the same check: {stderr}");
    assert!(stderr.contains("attempt to divide by zero"), "{stderr}");
}

/// The divisor the probe found first: `std::env::args().count() as i64 - 1` is
/// zero at run time and is not a literal anywhere, so nothing in the front end can
/// fold it. A body whose divisor comes from a call rather than from a `let` is the
/// shape that traps last, because the constant-divisor form is refused at compile
/// time and never reaches the lowering at all.
#[test]
fn a_divisor_from_a_call_panics_and_exits_101() {
    let source = r#"
fn main() {
    let b = std::env::args().count() as i64 - 1;
    println!("{}", 10i64 / b);
}
"#;
    let (stdout, code, stderr) = run_program("from-call", source);
    assert_eq!(stdout, "");
    assert_eq!(code, 101, "rustc's panic status: {stderr}");
    assert!(stderr.contains("attempt to divide by zero"), "rustc's message: {stderr}");
    // The frame names where the division failed, at the expression's own start —
    // rustc's `3:20` for this program — rather than an empty place.
    assert!(stderr.contains("from-call.rs:4:20:"), "the frame names the division: {stderr}");
    assert!(!stderr.contains("(null)"), "the place is never empty: {stderr}");
}

/// A float division by zero is `inf`, not a panic: rustc compiles `f64 / f64` to
/// a bare `fdiv`, and a program that panicked here would stop where rustc runs on.
/// The divisor is read at run time so no constant fold can answer it at compile
/// time.
#[test]
fn a_float_division_by_zero_is_infinity() {
    let source = r#"
fn main() {
    let mut i = 0;
    while i < 1 {
        let b = i as f64;
        let a = 1.0f64;
        println!("{}", a / b);
        i = i + 1;
    }
}
"#;
    let (stdout, code, _) = run_program("f64-div", source);
    assert_eq!(stdout, "inf\n");
    assert_eq!(code, 0, "a float division by zero is a value, not a panic");
}

/// The two shapes the machine cannot compute: `MIN / -1` and `MIN % -1`. This
/// build's integer arithmetic wraps, so the answers are `MIN` and `0` and the
/// process exits cleanly — what matters here is that no `SIGFPE` escapes, which is
/// the one thing an unguarded `idiv` did.
#[test]
fn the_extreme_quotient_wraps_instead_of_trapping() {
    let source = r#"
fn main() {
    let mut i = 0;
    while i < 1 {
        let d = 0 - i - 1;
        let q = (-2147483647 - 1) / d;
        let r = (-2147483647 - 1) % d;
        println!("{} {}", q, r);
        i = i + 1;
    }
}
"#;
    let (stdout, code, stderr) = run_program("i32-min", source);
    assert_eq!(code, 0, "the wrapped quotient has a value: {stderr}");
    assert_eq!(stdout, "-2147483648 0\n", "MIN / -1 is MIN and MIN % -1 is 0");
}

/// The frame owns a heap value when the panic fires, so the unwind walk releases
/// it — the element's glue and then the buffer, exactly once. A double free here
/// is the shape this test exists for: it would run the destructor twice, and the
/// second run is a write through a pointer the allocator already took back.
#[test]
fn the_frame_that_divides_releases_what_it_owns_once() {
    let source = r#"
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let rows = vec![Noisy { id: 1 }];
    let mut i = 0;
    while i < 1 {
        let b = i;
        println!("{}", 1 / b);
        i = i + 1;
    }
}
"#;
    let (stdout, code, stderr) = run_program("owned", source);
    assert_eq!(code, 101, "rustc's panic status: {stderr}");
    assert_eq!(stdout, "drop 1\n", "one release of the element the frame owned");
}
