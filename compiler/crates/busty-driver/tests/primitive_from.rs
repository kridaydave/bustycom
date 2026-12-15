//! `From<bool>` for the integer widths.
//!
//! core has `impl From<bool> for` every integer width — the flag as `1` or `0` —
//! and this build answered none of them: `u64::from(lo < p as u64)` was
//! `zmij`'s second wall (`src/lib.rs:190`), behind `mem::transmute` and
//! independent of it. It is the same cast the checker already lowers for
//! `flag as u64`, so the answer is that cast.
//!
//! What these tests pin is the value at every width, against rustc's, and that a
//! pair core does not have stays refused: `From` is a table, not "anything into
//! anything".

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-primitive-from-{}-{name}", std::process::id()));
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

/// `u64::from(flag)` is the `zmij` shape and the test is the shape of the whole
/// table: every width takes `true` as 1 and `false` as 0, signed and unsigned,
/// which is what rustc prints.
#[test]
fn every_integer_width_takes_a_bool_from() {
    let out = same_as_rustc(
        r#"
fn main() {
    let t = 3 < 4;
    let f = 3 > 4;
    println!("{} {} {} {}", u8::from(t), u16::from(f), u32::from(t), u64::from(f));
    println!("{} {} {}", u128::from(t), usize::from(t), i8::from(f));
    println!("{} {} {} {}", i16::from(t), i32::from(f), i64::from(t), i128::from(f));
    println!("{} {}", isize::from(t), u64::from(2 + 2 == 4));
}
"#,
        "widths",
    );
    assert_eq!(out, "1 0 1 0\n1 1 0\n1 0 1 0\n1 1\n");
}

/// The conversion is a value wherever a value goes: a struct field, an index, and
/// an arithmetic operand. (Not in a `const`: rustc refuses `From<bool>::from` in
/// constants and `const fn`s — issue #143874 — so a constant here would be a test
/// of something rustc will not build.)
#[test]
fn the_conversion_is_a_value_where_a_value_goes() {
    let out = same_as_rustc(
        r#"
struct Flags {
    on: u64,
}

fn main() {
    let big = 3u8 > 2u8;
    let f = Flags { on: u64::from(big) };
    let pick = [10, 20][usize::from(big)];
    println!("{} {} {}", f.on, pick, u32::from(big) as i32 + 40);
}
"#,
        "value",
    );
    assert_eq!(out, "1 20 41\n");
}

/// A pair core does not have is still refused: `From` here is the same table
/// rustc's is, not a conversion for any two types.
#[test]
fn a_pair_outside_the_table_stays_refused() {
    let dir = scratch("refusal");
    let file = dir.join("main.rs");
    std::fs::write(&file, "fn main() {\n    let x = u64::from(1.5);\n    println!(\"{}\", x);\n}\n")
        .expect("the program");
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
    assert!(!built.status.success(), "`u64::from(1.5)` was accepted and rustc refuses it");
}
