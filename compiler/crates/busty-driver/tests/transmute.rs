//! `core::mem::transmute`.
//!
//! A value's bytes read back as a type of the same width, which is the one way a
//! crate reaches a type this build declares opaquely: `zmij`'s `stdarch_x86.rs`
//! builds each of its sse2 vectors as `mem::transmute([e0, e1])` in a `const fn`,
//! from an array of the same sixteen bytes. Before this, `core::mem` shipped as a
//! module and `transmute` was not built in it, so the crate stopped at its first
//! line.
//!
//! What these tests pin is the *bytes*, against rustc's: every program prints the
//! fields it read out of the value the transmute answered, so a lowering that
//! zeroed the slot or moved the halves in the wrong order prints something rustc
//! does not. The mismatched-width case is a refusal that names both types and both
//! sizes, which is the information rustc's `E0512` gives.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-transmute-{}-{name}", std::process::id()));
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
    assert!(
        built.status.success(),
        "{} refused the program:\n{stderr}",
        compiler.display()
    );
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
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// `stderr` for a program expected to be refused before it runs.
fn refuse(source: &str, name: &str) -> String {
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
    assert!(!built.status.success(), "the program was accepted and should not have been");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// The `zmij` shape: a `const fn` that transmutes an array of same-width integers
/// into a two-field struct, read back field by field. The order is what makes the
/// answer checkable — `[e0, e1]` fills `lo` then `hi`, so a lowering that reversed
/// the halves prints `5 7` where rustc prints `7 5`.
#[test]
fn a_const_fn_transmute_fills_the_fields_in_memory_order() {
    let out = same_as_rustc(
        r#"
use core::mem;

struct Pair {
    lo: i64,
    hi: i64,
}

const fn set_epi64x(e1: i64, e0: i64) -> Pair {
    unsafe { mem::transmute([e0, e1]) }
}

const fn set_epi32(e3: i32, e2: i32, e1: i32, e0: i32) -> Pair {
    unsafe { mem::transmute([e0, e1, e2, e3]) }
}

fn main() {
    let a = set_epi64x(7, 5);
    println!("{} {}", a.lo, a.hi);
    let b = set_epi32(4, 3, 2, 1);
    println!("{} {}", b.lo, b.hi);
    let bytes: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let c: Pair = unsafe { mem::transmute(bytes) };
    println!("{:x} {:x}", c.lo, c.hi);
}
"#,
        "fields",
    );
    assert_eq!(out, "5 7\n8589934593 17179869187\n807060504030201 100f0e0d0c0b0a09\n");
}

/// The same bytes read back the other way, and across a width that is not an
/// integer: a `u64`'s pattern is an `f64`'s value, and an `f64`'s pattern is a
/// `u64`. Both are one store and one load, so the pair must survive the round trip.
#[test]
fn a_transmute_reads_the_bytes_back_at_the_other_type() {
    let out = same_as_rustc(
        r#"
use core::mem;

fn main() {
    let bits: u64 = 0x400921fb54442d18;
    let value: f64 = unsafe { mem::transmute(bits) };
    println!("{}", value as i64);
    let back: u64 = unsafe { mem::transmute(value) };
    println!("{:x}", back);
    let word: [u8; 8] = [1, 0, 0, 0, 0, 0, 0, 0];
    let number: u64 = unsafe { mem::transmute(word) };
    println!("{}", number);
}
"#,
        "round-trip",
    );
    assert_eq!(out, "3\n400921fb54442d18\n1\n");
}

/// Two widths that are not the same are refused, and the sentence names both types
/// and both sizes: a transmute that truncated would print a number rustc never
/// builds.
#[test]
fn a_mismatched_width_is_refused_with_both_types_named() {
    let stderr = refuse(
        r#"
use core::mem;

fn main() {
    let a: u8 = 1;
    let b: u64 = unsafe { mem::transmute(a) };
    println!("{}", b);
}
"#,
        "mismatch",
    );
    assert!(stderr.contains("transmute"), "{stderr}");
    assert!(stderr.contains("u8") && stderr.contains("(1 bytes)"), "{stderr}");
    assert!(stderr.contains("u64") && stderr.contains("(8 bytes)"), "{stderr}");
}
