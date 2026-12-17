//! `Result::unwrap_err`: the `Err` payload, and the panic `Ok` unwinds to.
//!
//! `unwrap` has been the prelude's since the `Result` module was written; its
//! mirror is the same body read the other way, so a program that matches on an
//! error and then takes it out — `errors/error_enum`'s
//! `check("a", 9, 4).unwrap_err()` — was refused with `E0599` on a method `std`
//! declares.
//!
//! Two tests. The first pins rustc's bytes on both backends, with a payload that
//! owns a buffer (`Vec<u8>`) beside the borrowed one, because the three words
//! have to move out of the `Err` arm rather than be copied out of a slot the
//! `match` then frees. The second pins the panic: `unwrap_err` on an `Ok` ends
//! the process with status 101 having printed what came before it, and an
//! implementation that read the `Ok` payload instead would print it and exit 0.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-unwrap-err-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile `source` with bustc, the LLVM text arm selected when `llvm` is set.
/// Answers the build's stderr and the `probe` binary, or the stderr alone when the
/// build refused.
fn build(dir: &Path, name: &str, source: &str, llvm: bool) -> (String, Option<PathBuf>) {
    let file = dir.join(format!("{name}.rs"));
    std::fs::write(&file, source).expect("the program is written out");
    let out = dir.join(format!("{name}-out"));
    std::fs::create_dir_all(&out).expect("an output directory");
    let mut command = Command::new(bustc());
    command
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .current_dir(dir);
    if llvm {
        command.env("BUSTY_BACKEND", "llvm");
    }
    let built = command.output().expect("bustc runs");
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    if built.status.success() {
        (stderr, Some(out.join("probe")))
    } else {
        (stderr, None)
    }
}

/// The payload shapes rustc's `unwrap_err` hands out: text built in the arm, a
/// vector whose buffer moves to the binding, and a `&'static str`.
const UNWRAP_ERR: &str = r#"fn parse(text: &str) -> Result<i32, String> {
    match text.parse::<i32>() {
        Ok(n) => Ok(n),
        Err(_) => Err(format!("not a number: {}", text)),
    }
}

fn main() {
    println!("{}", parse("42").unwrap());
    println!("{}", parse("nope").unwrap_err());
    let owned: Result<Vec<u8>, Vec<u8>> = Err(vec![1, 2, 3]);
    println!("{:?}", owned.unwrap_err());
    let named: Result<(), &'static str> = Err("empty");
    println!("{}", named.unwrap_err());
}
"#;

const UNWRAP_ERR_STDOUT: &str = "42\nnot a number: nope\n[1, 2, 3]\nempty\n";

#[test]
fn unwrap_err_answers_the_err_payload_on_both_backends() {
    let dir = scratch("payload");
    let (stderr, binary) = build(&dir, "payload", UNWRAP_ERR, false);
    let Some(binary) = binary else {
        panic!("this build refused `Result::unwrap_err`, which rustc reads:\n{stderr}")
    };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        UNWRAP_ERR_STDOUT,
        "the native arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );

    let (stderr, binary) = build(&dir, "payload-llvm", UNWRAP_ERR, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the payload
    // the arm moved out, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused `Result::unwrap_err`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        UNWRAP_ERR_STDOUT,
        "the LLVM arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `unwrap_err` on an `Ok` is a panic, and rustc's is status 101 after whatever
/// printed before it. An arm that read the `Ok` payload would print `7` and exit
/// 0 — the permissive direction, where the answer looks like a success.
#[test]
fn unwrap_err_on_an_ok_panics_after_what_came_before_it() {
    let dir = scratch("ok");
    let source = r#"fn main() {
    let good: Result<i32, &str> = Ok(7);
    println!("before");
    println!("{}", good.unwrap_err());
}
"#;
    let (stderr, binary) = build(&dir, "ok", source, false);
    let Some(binary) = binary else { panic!("this build refused a plain `unwrap_err`:\n{stderr}") };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "before\n", "the lines printed before the panic are wrong");
    assert_eq!(ran.status.code(), Some(101), "an `unwrap_err` on an `Ok` did not end the process like rustc's panic");
    let _ = std::fs::remove_dir_all(&dir);
}
