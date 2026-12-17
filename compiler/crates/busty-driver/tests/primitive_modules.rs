//! `core::u32::MAX` — a primitive's own bound reached through the module rustc
//! re-exports it under.
//!
//! memchr 2.8.3 answers a `usize` that will not fit a `u32` with `core::u32::MAX`
//! (`src/memmem/searcher.rs:916`), and this build refused it as "`core` ships as a
//! module and `u32` is not built in it yet". The module now ships for a crate that
//! writes one of the paths, with the type's `MIN` and `MAX` and nothing else, which
//! is the whole of what rustc's `int_module!` generates.
//!
//! The boundaries are the two directions a surface can be wrong: a *name* rustc's
//! module does not have (`BITS` is an associated constant of the type, so
//! `core::u32::BITS` is `E0425`), and the module written where a type is expected
//! (`E0573`), because building the module must not make the path a type.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-primitive-modules-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(dir: &Path, name: &str, source: &str) -> std::process::Output {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("the program is written out");
    Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&path)
        .arg("-o")
        .arg(dir.join(format!("{name}.out")))
        .output()
        .expect("this compiler runs")
}

#[test]
fn a_primitives_bound_reads_through_its_module() {
    let dir = scratch("max");
    let built = build(
        &dir,
        "max.rs",
        r#"
fn main() {
    let a: u32 = core::u32::MAX;
    let b: u8 = std::u8::MAX;
    let c: usize = core::usize::MAX;
    println!("{} {} {}", a, b, c);
}
"#,
    );
    assert!(built.status.success(), "the module's constants resolve: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("max.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        format!("{} {} {}\n", u32::MAX, u8::MAX, usize::MAX),
        "each is the type's own bound: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
}

#[test]
fn a_name_the_module_does_not_carry_is_e0425() {
    let dir = scratch("bits");
    let built = build(
        &dir,
        "bits.rs",
        r#"
fn main() {
    let bits = core::u32::BITS;
    println!("{}", bits);
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "the shape is refused: {stderr}");
    assert!(stderr.contains("error[E0425]"), "the code is rustc's own: {stderr}");
    assert!(stderr.contains("`BITS` in module `core::u32`"), "the refusal names the module: {stderr}");
}

#[test]
fn the_module_is_not_a_type() {
    let dir = scratch("as-type");
    let built = build(
        &dir,
        "as_type.rs",
        r#"
fn main() {
    let x: core::u32 = 5;
    println!("{}", x);
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "the shape is refused: {stderr}");
    assert!(stderr.contains("error[E0573]"), "the code is rustc's own: {stderr}");
    assert!(stderr.contains("expected type, found module `core::u32`"), "the refusal is rustc's sentence: {stderr}");
}
