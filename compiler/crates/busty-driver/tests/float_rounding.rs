//! `floor`, `ceil` and `sqrt`: the three float methods that are a rounding or a
//! root rather than a reinterpretation.
//!
//! The float table carried `to_bits`, `abs`, `classify`, `is_nan` and `is_finite`,
//! every one of them an integer read of the bits. The arithmetic a user writes —
//! `1.5_f64.floor()`, `2.0_f64.sqrt()` — was refused by name, so a program whose
//! answer is two lines of float arithmetic compiled nowhere. `probe/numbers/
//! float_arithmetic` is that program, and this is its smallest form.
//!
//! What these tests pin is the value rustc's answers at both widths, and the three
//! places a rounding could quietly disagree: a `NaN` (which stays the `NaN` it
//! was), an infinity (which stays itself), and `-0.0` under `ceil` (which keeps
//! its sign, so the answer prints `-0`). `sqrt` of a negative is the `NaN` rustc
//! answers rather than a panic. A program that prints the right digits from the
//! wrong bits would pass on the ordinary values and fail on these.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-float-rounding-{}-{name}", std::process::id()));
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
    let (theirs, _) = build_and_run(Path::new("rustc"), source, name);
    assert_eq!(ours, theirs, "`{name}` printed differently than under rustc");
    ours
}

/// The three methods answer rustc's value at `f64`, positive and negative, so a
/// truncation towards zero or a sign dropped on the way in reads here.
#[test]
fn the_three_are_the_values_rustc_answers_at_f64() {
    let out = same_as_rustc(
        r#"
fn main() {
    println!("{} {}", 1.5_f64.floor(), 1.5_f64.ceil());
    println!("{} {}", (-1.5_f64).floor(), (-1.5_f64).ceil());
    println!("{} {}", 2.0_f64.sqrt(), 2.25_f64.sqrt());
    println!("{} {}", 1.0_f64.floor(), 1.0_f64.ceil());
}
"#,
        "values",
    );
    assert_eq!(out, "1 2\n-2 -1\n1.4142135623730951 1.5\n1 1\n");
}

/// `f32` too, and compared by the bits rather than by the digits: rustc versions
/// print the shortest `f32` differently (1.96 says `1.4142136`, 1.99 says
/// `1.4142135`), and the value this test is about is the four bytes, not the text.
#[test]
fn the_f32_width_answers_the_same_four_bytes() {
    let out = same_as_rustc(
        r#"
fn main() {
    println!("{} {}", 1.5_f32.floor() == 1.0_f32, 1.5_f32.ceil() == 2.0_f32);
    println!("{} {}", (-1.5_f32).floor() == -2.0_f32, (-1.5_f32).ceil() == -1.0_f32);
    println!("{}", 2.0_f32.sqrt().to_bits() == 0x3fb5_04f3_u32);
    println!("{}", 2.0_f64.sqrt().to_bits() == 0x3ff6_a09e_667f_3bcd_u64);
}
"#,
        "f32",
    );
    assert_eq!(out, "true true\ntrue true\ntrue\ntrue\n");
}

/// The three values a rounding could disagree about without an ordinary example
/// showing it: a `NaN` passes through, an infinity passes through, and `-0.0`
/// keeps its sign under `ceil`.
#[test]
fn a_nan_an_infinity_and_a_negative_zero_pass_through() {
    let out = same_as_rustc(
        r#"
fn main() {
    let nan = f64::NAN;
    println!("{} {} {}", nan.floor(), nan.ceil(), nan.sqrt());
    let inf = f64::INFINITY;
    println!("{} {} {}", inf.floor(), inf.ceil(), inf.sqrt());
    println!("{} {}", (-inf).floor(), (-inf).ceil());
    println!("{}", (-0.0_f64).ceil());
    println!("{} {}", (-0.0_f64).floor(), (-0.0_f64).sqrt());
    let n32 = f32::NAN;
    println!("{} {} {}", n32.floor(), n32.ceil(), n32.sqrt());
}
"#,
        "special",
    );
    assert_eq!(
        out,
        "NaN NaN NaN\n\
         inf inf inf\n\
         -inf -inf\n\
         -0\n\
         -0 -0\n\
         NaN NaN NaN\n"
    );
}

/// `sqrt` of a negative is a `NaN` — rustc's answer, not a panic and not `-0`.
#[test]
fn a_negative_root_is_a_nan() {
    let out = same_as_rustc(
        r#"
fn main() {
    let r = (-4.0_f64).sqrt();
    println!("{} {}", r, r.is_nan());
    let s = (-4.0_f32).sqrt();
    println!("{} {}", s, s.is_nan());
}
"#,
        "negative",
    );
    assert_eq!(out, "NaN true\nNaN true\n");
}

/// The whole method set on one value, in one program, so a float that reaches the
/// table at all keeps every row it had.
#[test]
fn the_rounding_sits_beside_the_bit_reads_it_was_added_to() {
    let out = same_as_rustc(
        r#"
fn main() {
    let x = 3.7_f64;
    println!("{} {} {}", x.abs(), x.floor(), x.ceil());
    println!("{} {} {}", x.is_nan(), x.is_finite(), x.to_bits() == x.to_bits());
    let r = &x;
    println!("{}", r.floor());
}
"#,
        "alongside",
    );
    assert_eq!(out, "3.7 3 4\nfalse true true\n3\n");
}

/// A name the table does not carry is still refused, and refused as a float method
/// rather than as a method the program never declared: `fract` and `powi` are
/// rustc's, this build does not lower them, and the refusal has to say so.
#[test]
fn the_names_the_table_still_lacks_are_refused_by_name() {
    // `round` and `trunc` moved out of this list when they were implemented;
    // what is left is still the table's gaps, and a name that stops being refused
    // because it was added belongs here only until it is added.
    for name in ["fract", "powi", "signum"] {
        let source = format!("fn main() {{\n    let x = 1.5_f64.{name}();\n    println!(\"{{}}\", x);\n}}\n");
        let stderr = {
            let dir = scratch("refused");
            let file = dir.join("main.rs");
            std::fs::write(&file, &source).expect("the program");
            let built = Command::new(bustc())
                .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
                .arg("--out-dir")
                .arg(&dir)
                .arg(&file)
                .output()
                .expect("the compiler runs");
            let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
            let _ = std::fs::remove_dir_all(&dir);
            assert!(!built.status.success(), "accepted `{name}`, which this build does not lower");
            stderr
        };
        assert!(
            stderr.contains(&format!("a float method this build does not implement (`{name}`)")),
            "`{name}` was refused as something other than a missing float method:\n{stderr}"
        );
    }
}
