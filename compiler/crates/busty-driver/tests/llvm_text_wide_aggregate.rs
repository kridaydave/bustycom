//! A wide aggregate in the LLVM backend's module text.
//!
//! An LLVM `load` of an array or a struct names every member, and X86 instruction
//! selection expands that load into one access per member. So a copy of a large
//! array value written as `load [N x T]` / `store [N x T]` is N accesses, and a
//! half-megabyte array — one value and one length in the source — killed the pass
//! with `PLEASE submit a bug report` at 65536 elements. That ceiling was this
//! codegen's, not the assembler's: the same array copied as bytes assembles.
//!
//! The three corpus cases that pinned that ceiling (`arrays/large_byte_repeat.rs`,
//! `arrays/large_i64_repeat.rs`, `arrays/repeat_bytes_at_bound.rs`) are judged by
//! the conformance rig, which a `cargo test` run does not do. This is the same
//! claim inside the compiler lane, in the shapes a repeat-built array reaches: a
//! binding that copies it, a reassignment, and a tuple that holds one.
//!
//! The test asserts the program's own output, not the module text: a copy either
//! lowers to a program that prints what `rustc` prints or it does not compile.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-llvm-wide-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

const PROGRAM: &str = r#"fn main() {
    // One value and one length: 65535 elements is the bound a *written* length is
    // held to, and a repeat is not one — the fill is a loop and the copy is bytes.
    let a = [0u8; 524288];
    let b = a;
    println!("{} {} {}", a[0], a[262144], a[524287]);
    println!("{}", b[262144]);
    println!("{}", a.len());

    let mut c = [7u8; 100000];
    c[99999] = 9;
    let d = c;
    println!("{} {} {}", d[0], d[99998], d[99999]);

    // A tuple wider than two words, with an array member: built in its slot, one
    // member at a time, rather than as an `insertvalue` of the whole array.
    let e = [5i64; 100000];
    let t = (e, 3u32);
    println!("{} {} {}", t.0[0], t.0[99999], t.1);
}
"#;

const EXPECTED: &str = "0 0 0\n0\n524288\n7 7 9\n5 5 3\n";

#[test]
fn a_wide_aggregate_survives_the_llvm_backend() {
    let dir = scratch("program");
    let file = dir.join("main.rs");
    std::fs::write(&file, PROGRAM).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .env("BUSTY_BACKEND", "llvm")
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    // The backend needs an assembler — a child `llc`/`clang`, or the in-process
    // helper this build was not compiled with. Neither is a statement about the
    // module text, so this test says out loud that it did not run.
    if !built.status.success() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM backend's text was not exercised:\n{stderr}");
        return;
    }
    assert!(built.status.success(), "the LLVM backend refused a wide aggregate:\n{stderr}");
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        EXPECTED,
        "the program printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same three shapes through the encoder the default build runs, so a fix that
/// made the text arm work by breaking the native one is red here rather than on the
/// next landing.
#[test]
fn the_same_program_runs_natively() {
    let dir = scratch("native");
    let file = dir.join("main.rs");
    std::fs::write(&file, PROGRAM).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2021", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    assert!(
        built.status.success(),
        "the native backend refused a wide aggregate:\n{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), EXPECTED, "the native backend printed the wrong lines");
    let _ = std::fs::remove_dir_all(&dir);
}
