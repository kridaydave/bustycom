//! `Result::expect`: `unwrap` with rustc's message in front of the panic.
//!
//! The prelude's `impl<T, E> Result<T, E>` declared `unwrap`, `unwrap_err`,
//! `is_ok` and `is_err`, and the checker's `Option::expect` arm had no `Result`
//! twin, so `s.parse::<TokenStream>().expect("invalid token stream")` — `quote`
//! 1.0.47's `runtime.rs:282` — was refused with
//!
//! ```text
//! error[E0599]: no method named `expect` found for enum `Result` in the current scope
//! ```
//!
//! on a program with no dependency at all. The method is the prelude's now, and
//! rustc's text for it is `{msg}: {err:?}`, which needs the error's `Debug`: that
//! bound is why it is an `impl` of its own rather than a fifth body in the one
//! above, so an error without a `Debug` still answers `is_ok` and `unwrap`.
//!
//! Three tests. The first pins rustc's bytes on the `Ok` paths, including the two
//! spellings a caller writes: the message's answer typed by a `let` annotation
//! and the same answer read off a return position. The second pins the panic —
//! status 101, the lines before it, and rustc's message line; an arm that handed
//! back the `Err` payload or an empty message would print a different line, and
//! one that read the wrong slot would print the payload and exit 0. The third is
//! the absence the wall is about: the old sentence is gone from the diagnostic,
//! asserted rather than assumed, so a build that grew the method and kept a
//! refusal it can no longer reach fails here.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-result-expect-{}-{name}", std::process::id()));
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

/// The `Ok` paths a caller writes: the payload typed by a `let` annotation, one
/// read off a return position, a `()` payload and an error type that is not the
/// same one twice — plus `expect`'s answer reaching a `?`, which is the shape a
/// body that returns a `Result` writes.
const EXPECT_OK: &str = r#"#[derive(Debug)]
struct E;

fn ok8() -> Result<u8, E> {
    Ok(4)
}

fn tail() -> u8 {
    let n = ok8().expect("tail failed");
    n + 1
}

fn nested() -> Result<u8, E> {
    let inner: Result<Result<u8, E>, E> = Ok(Ok(5));
    let n = inner.expect("outer")?;
    let m = ok8()?;
    Ok(n + m)
}

fn main() {
    let n: u8 = ok8().expect("x");
    println!("{}", n);
    println!("{}", tail());
    println!("{}", nested().unwrap());
    let unit: Result<(), E> = Ok(());
    println!("{:?}", unit.expect("unit failed"));
    let named: Result<&'static str, String> = Ok("ok-text");
    println!("{}", named.expect("y"));
}
"#;

const EXPECT_OK_STDOUT: &str = "4\n5\n9\n()\nok-text\n";

#[test]
fn expect_answers_the_ok_payload_on_both_backends() {
    let dir = scratch("payload");
    let (stderr, binary) = build(&dir, "payload", EXPECT_OK, false);
    let Some(binary) = binary else {
        panic!("this build refused `Result::expect`, which rustc reads:\n{stderr}")
    };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        EXPECT_OK_STDOUT,
        "the native arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );

    let (stderr, binary) = build(&dir, "payload-llvm", EXPECT_OK, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the payload
    // the arm handed out, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused `Result::expect`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        EXPECT_OK_STDOUT,
        "the LLVM arm printed the wrong lines (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// rustc's message for `Result::expect` is `{msg}: {err:?}` — the program's own
/// text, a colon, and the error's `Debug` — and the process ends with status 101
/// after whatever printed before it. A payload that owns a buffer is here beside
/// the unit one because `{:?}` of `String` writes its quotes and of `()` writes
/// `()`, which is the part of the body a fixed sentence could not produce.
const EXPECT_ERR: &str = r#"#[derive(Debug)]
struct E;

fn boom() -> Result<u8, E> {
    Err(E)
}

fn main() {
    println!("before");
    println!("{}", boom().expect("boom failed"));
}
"#;

#[test]
fn expect_on_an_err_panics_with_rustcs_message() {
    let dir = scratch("err");
    let (stderr, binary) = build(&dir, "err", EXPECT_ERR, false);
    let Some(binary) = binary else { panic!("this build refused `Result::expect` on an `Err`:\n{stderr}") };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "before\n",
        "the lines printed before the panic are wrong (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(101), "an `Err` under `expect` did not end the process like rustc's panic");
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert!(
        stderr.contains("boom failed: E"),
        "the panic did not carry rustc's `{{msg}}: {{err:?}}` line, which is `boom failed: E`:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The wall's own sentence, asserted absent: a program that calls
/// `Result::expect` compiles, and no diagnostic mentions a missing `expect` on a
/// `Result` — while an error that has no `Debug` still refuses, naming the bound
/// rather than the name, which is the direction that proves the method is there
/// and checked rather than looked up generously.
#[test]
fn the_missing_expect_sentence_is_gone() {
    let dir = scratch("absence");
    let (stderr, binary) = build(&dir, "absence", EXPECT_OK, false);
    let old = "no method named `expect` found for enum `Result`";
    assert!(
        !stderr.contains(old),
        "the build still says `{old}` for a program that calls `Result::expect`:\n{stderr}"
    );
    assert!(binary.is_some(), "a program calling `Result::expect` was refused:\n{stderr}");

    let no_debug = r#"struct NoDebug;

fn f() -> Result<u8, NoDebug> {
    Err(NoDebug)
}

fn main() {
    println!("{}", f().expect("m"));
}
"#;
    let (stderr, binary) = build(&dir, "no-debug", no_debug, false);
    assert!(binary.is_none(), "an error without a `Debug` was accepted by `expect`, which rustc refuses");
    assert!(!stderr.contains(old), "an error without a `Debug` is reported as a missing method rather than a bound:\n{stderr}");
    assert!(
        stderr.contains("NoDebug: Debug") || stderr.contains("`NoDebug`"),
        "the refusal does not name the `Debug` bound rustc asks for:\n{stderr}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
