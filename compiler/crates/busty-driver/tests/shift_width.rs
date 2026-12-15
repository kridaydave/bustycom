//! The width of an integer this body left open, when a shift reads it first.
//!
//! rustc types `0` as an integer *variable*: nothing decides its width until a use
//! does, and only a body whose uses decided nothing takes the `i32` fallback. A
//! shift decides nothing — a shift's count is any integer width, and its own width
//! is the position's — so `let mut idx = 0; let _ = idx >> 2; d[idx]` is a `usize`
//! index. This build settled both operands of a shift on the fallback the moment it
//! read them, so the shift decided `idx` before the index that names it was read:
//! `E0308 expected usize, found i32` on a program rustc compiles. `zmij`'s
//! `ExpFloatShuffleTable::new` is that program (`idx >> 2`, then `data[out + i]`),
//! and it is the wall this file was written from.
//!
//! Each program prints what rustc prints, byte for byte; the last one is the
//! boundary the accepted programs must not widen, and is refused the way rustc
//! refuses it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-shift-width-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Build one program with `compiler` and run it: `(stdout, stderr)`.
fn build_and_run(compiler: &Path, source: &str, name: &str) -> (String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(compiler)
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("the compiler runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(built.status.success(), "{} refused the program:\n{stderr}", compiler.display());
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        ran.status.success(),
        "the program exited {:?}:\n{}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    (String::from_utf8_lossy(&ran.stdout).into_owned(), stderr)
}

/// The stdout both compilers must produce from one program.
fn same_as_rustc(source: &str, name: &str) -> String {
    let (ours, _) = build_and_run(&bustc(), source, name);
    let (theirs, _) = build_and_run(Path::new("rustc"), source, &format!("{name}-rustc"));
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// `(exit code, stderr)` for a program expected to be refused before it runs.
fn refuse(source: &str, name: &str) -> (Option<i32>, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    (built.status.code(), String::from_utf8_lossy(&built.stderr).into_owned())
}

/// A shift read before the index that names the width: the index decides, and every
/// element reads back what was written at the place its own index computed.
#[test]
fn a_shift_before_an_index_leaves_the_index_to_name_the_width() {
    let out = same_as_rustc(
        r#"
fn main() {
    let mut d = [0u8; 8];
    let mut idx = 0;
    let _folded = idx >> 1;
    while idx < 4 {
        d[idx * 2] = 10 + idx as u8;
        idx += 1;
    }
    println!("{} {} {} {}", d[0], d[2], d[4], d[6]);
}
"#,
        "shift-then-index",
    );
    assert_eq!(out, "10 11 12 13\n");
}

/// A shift's count is any integer width of its own, so a later use of it decides
/// what the shift did not: rustc accepts `let mut n = 0; let _ = 1u16 << n;` and then
/// reads `n` as a `u16`, and prints a value a settled `i32` could not carry.
#[test]
fn a_shift_count_takes_the_width_its_later_use_names() {
    let out = same_as_rustc(
        r#"
fn main() {
    let mut n = 0;
    let shifted = 1u16 << n;
    let width: u16 = n;
    let wide = 40000u16 << width;
    println!("{} {}", shifted, wide);
}
"#,
        "count-width",
    );
    assert_eq!(out, "1 40000\n");
}

/// The shift's own value in an index position: the position asks for a `usize`, so
/// the shift is one, and the element it names is the one written.
#[test]
fn a_shift_in_an_index_position_is_the_index_width() {
    let out = same_as_rustc(
        r#"
fn main() {
    let mut n = 1;
    let mut d = [0u8; 8];
    d[n << 2] = 9;
    println!("{} {}", d[4], d[n << 2]);
}
"#,
        "shift-index",
    );
    assert_eq!(out, "9 9\n");
}

/// A width the position names is still the position's: `let x: u8 = 1 << 3` is a
/// `u8` shift that overflows nothing, and a `u128` shift of 83 keeps its high bits.
#[test]
fn an_expectation_still_names_the_shifts_width() {
    let out = same_as_rustc(
        r#"
fn main() {
    let x: u8 = 1 << 3;
    let wide = 1u128 << 83;
    println!("{} {}", x, wide >> 83);
}
"#,
        "expectation",
    );
    assert_eq!(out, "8 1\n");
}

/// A shift whose operand nothing else names still falls back to `i32`, which is
/// rustc's rule and the reason the change left the fallback in place.
#[test]
fn an_open_width_nothing_names_still_falls_back_to_i32() {
    let out = same_as_rustc(
        r#"
fn main() {
    let mut x = 6;
    println!("{}", x >> 1);
    let y: i32 = x;
    println!("{}", y);
}
"#,
        "fallback",
    );
    assert_eq!(out, "3\n6\n");
}

/// The count's width is not the position's, either: the position names the
/// *shift's* width, and the count keeps its own evidence. rustc accepts both of
/// these, and painting the count the position's width refused the second statement
/// of each — this change's own first defect, caught by the pair.
#[test]
fn the_count_keeps_its_own_width_when_the_position_names_the_shifts() {
    let out = same_as_rustc(
        r#"
fn main() {
    let mut n = 0;
    let x: u8 = 3 >> n;
    let y: i32 = n;
    println!("{} {}", x, y);
    let mut m = 0;
    let a: u8 = 3 << m;
    let b: u16 = m;
    println!("{} {}", a, b);
}
"#,
        "count-position",
    );
    assert_eq!(out, "3 0\n3 0\n");
}

/// The boundary: a width a declaration *did* name is not re-inferred by a later
/// use. `n` is an `i32`, so `n << 1` is an `i32`, and an array is not indexed by
/// one — `E0277` under rustc, and a refusal here rather than a shifted pointer.
#[test]
fn an_i32_shift_is_still_no_index() {
    let (code, stderr) = refuse(
        r#"
fn main() {
    let mut d = [0u8; 4];
    let n: i32 = 1;
    d[n << 1] = 7;
    println!("{}", d[2]);
}
"#,
        "i32-index",
    );
    assert_ne!(code, Some(0), "an `i32` index was accepted:\n{stderr}");
    assert!(
        stderr.contains("mismatched types: expected `usize`, found `i32`"),
        "and the refusal names the width it met:\n{stderr}"
    );
}
