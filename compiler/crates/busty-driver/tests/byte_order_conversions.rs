//! `to_le` and `to_be`, the two byte-order rows the integer method table lacked.
//!
//! `zmij` counts the bytes before the first non-zero one with
//! `(70 - ((x.to_le() << 1) | 1).leading_zeros() as usize) / 8`, and `to_le` on a
//! `u64` was `E0599 no method named to_le found for u64` at `src/lib.rs:762:15`.
//! The table already carried `swap_bytes`, `to_le_bytes`, `to_be_bytes` and the
//! `from_*_bytes` pair, so the gap was the four rows that convert a *value*
//! between orders: `to_le`/`to_be` as methods and `from_le`/`from_be` as the
//! associated functions rustc puts beside them.
//!
//! What these tests pin is the value at every width against rustc's — including
//! the one-byte widths, where the conversion is the identity and a table built
//! from `bits() - 8` would drop the row, and `u128`/`i128`, the path most likely to
//! be missing — and that the same name on a type that is not an integer stays
//! refused. The table has no catch-all: `1.5f64.to_le()` and `[1u8, 2].to_le()`
//! are not methods under rustc and are not methods here.
//!
//! These are `const fn` in rustc and the table records no constness for any
//! integer method, so a conversion in a constant initialiser is refused the same
//! way `swap_bytes` already is: the const evaluator folds no method of this
//! family. Every use `zmij` makes of them is in a plain body, which is what these
//! tests build.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-byte-order-{}-{name}", std::process::id()));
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

/// Whether the compiler accepts one program, and what it says when it does not.
fn refused(compiler: &Path, source: &str, name: &str) -> String {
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
    let _ = std::fs::remove_dir_all(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "{} accepted a program rustc refuses:\n{source}", compiler.display());
    stderr
}

/// Every width converts in both orders, and the value is rustc's.
///
/// The line order walks unsigned then signed at each width. The `u8` and `i8`
/// lines are the identity on all four spellings; the `u128`/`i128` lines print the
/// answer as a high/low `u64` pair because this build does not format a 128-bit
/// integer in hex.
#[test]
fn every_integer_width_converts_in_both_byte_orders() {
    let out = same_as_rustc(
        r#"
fn main() {
    let v: u64 = 0x0102030405060708;
    println!("{:x} {:x}", v.to_le(), v.to_be());
    println!("{:x} {:x}", u64::from_le(v), u64::from_be(v));
    println!("{} {} {} {}", 0x12u8.to_le(), 0x12u8.to_be(), u8::from_le(0x12), u8::from_be(0x12));
    println!("{} {} {} {}", (-2i8).to_le(), (-2i8).to_be(), i8::from_le(-2), i8::from_be(-2));
    println!("{:x} {:x} {:x} {:x}", 0x1234u16.to_le(), 0x1234u16.to_be(), u16::from_le(0x3412), u16::from_be(0x1234));
    println!("{} {} {} {}", (-2i16).to_le(), (-2i16).to_be(), i16::from_le(-2), i16::from_be(-2));
    println!("{:x} {:x}", 0x12345678u32.to_le(), 0x12345678u32.to_be());
    println!("{} {}", (-2i32).to_be(), i32::from_be(-2));
    println!("{:x} {:x}", 0x0102030405060708u64.to_le(), 0x0102030405060708u64.to_be());
    println!("{} {}", (-2i64).to_be(), i64::from_be(-2));
    let big: u128 = 0x0102030405060708090a0b0c0d0e0f10;
    let le: u128 = big.to_le();
    let be: u128 = big.to_be();
    println!("{:x} {:x} {:x} {:x}", (le >> 64) as u64, le as u64, (be >> 64) as u64, be as u64);
    let fle: u128 = u128::from_le(le);
    let fbe: u128 = u128::from_be(be);
    println!("{:x} {:x} {:x} {:x}", (fle >> 64) as u64, fle as u64, (fbe >> 64) as u64, fbe as u64);
    let sbig: i128 = -2;
    let swapped: i128 = sbig.to_be();
    let back: i128 = i128::from_be(swapped);
    println!("{:x} {:x} {:x} {:x}", (swapped >> 64) as u64, swapped as u64, (back >> 64) as u64, back as u64);
    let a: usize = 0x0102030405060708;
    let b: isize = 0x0102030405060708;
    println!("{:x} {:x} {:x}", a.to_le(), a.to_be(), usize::from_be(a));
    println!("{:x} {:x}", b.to_le(), b.to_be());
}
"#,
        "widths",
    );
    assert_eq!(
        out,
        "102030405060708 807060504030201\n\
         102030405060708 807060504030201\n\
         18 18 18 18\n\
         -2 -2 -2 -2\n\
         1234 3412 3412 3412\n\
         -2 -257 -2 -257\n\
         12345678 78563412\n\
         -16777217 -16777217\n\
         102030405060708 807060504030201\n\
         -72057594037927937 -72057594037927937\n\
         102030405060708 90a0b0c0d0e0f10 100f0e0d0c0b0a09 807060504030201\n\
         102030405060708 90a0b0c0d0e0f10 102030405060708 90a0b0c0d0e0f10\n\
         feffffffffffffff ffffffffffffffff ffffffffffffffff fffffffffffffffe\n\
         102030405060708 807060504030201 807060504030201\n\
         102030405060708 807060504030201\n"
    );
}

/// The bytes and back: `to_*_bytes` answers the order, `from_*_bytes` reads it, and
/// the conversion of the value agrees with the array it would have been read from.
#[test]
fn the_byte_arrays_and_the_values_agree() {
    let out = same_as_rustc(
        r#"
fn main() {
    let v: u64 = 0x0102030405060708;
    let le = v.to_le_bytes();
    let be = v.to_be_bytes();
    println!("{:02x}{:02x} {:02x}{:02x}", le[0], le[7], be[0], be[7]);
    println!("{:x} {:x}", u64::from_le_bytes(be), u64::from_be_bytes(le));
    println!("{:x} {:x}", v.to_le(), v.to_be());
    let w: u16 = 0x1234;
    println!("{:x} {:x}", u16::from_be_bytes([0x12, 0x34]), u16::from_le_bytes([0x34, 0x12]));
    println!("{} {}", u16::from_be(w.to_le()) == w.swap_bytes(), u16::from_le(w.to_be()) == w.swap_bytes());
}
"#,
        "arrays",
    );
    assert_eq!(out, "0801 0108\n807060504030201 807060504030201\n102030405060708 807060504030201\n1234 1234\ntrue true\n");
}

/// `zmij`'s own expression: the sentinel bit and the shift count, at `src/lib.rs:762`.
#[test]
fn zmij_counts_the_bytes_before_the_first_non_zero_one() {
    let out = same_as_rustc(
        r#"
fn count_trailing_nonzeros(x: u64) -> usize {
    (70 - ((x.to_le() << 1) | 1).leading_zeros() as usize) / 8
}

fn main() {
    println!("{} {} {}", count_trailing_nonzeros(0x0102030405060708), count_trailing_nonzeros(0x0000000000000001), count_trailing_nonzeros(0));
}
"#,
        "zmij",
    );
    assert_eq!(out, "8 1 0\n");
}

/// A `to_le`-shaped name on a type the build does not model as an integer is still
/// refused. `to_le` is a row in the integer table, not a method every type has.
#[test]
fn a_conversion_on_a_type_that_is_not_an_integer_stays_refused() {
    for source in [
        "fn main() {\n    let x = 1.5f64.to_le();\n    println!(\"{}\", x);\n}\n",
        "fn main() {\n    let x = true.to_be();\n    println!(\"{}\", x);\n}\n",
        "fn main() {\n    let x = [1u8, 2].to_le();\n    println!(\"{}\", x[0]);\n}\n",
        "fn main() {\n    let s = String::new();\n    let x = s.to_le();\n    println!(\"{}\", x);\n}\n",
        "fn main() {\n    let x = u64::from_le(1.5f64);\n    println!(\"{}\", x);\n}\n",
    ] {
        refused(Path::new("rustc"), source, "refused");
        refused(&bustc(), source, "refused");
    }
}
