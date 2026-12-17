//! `as_mut_ptr` is the buffer word behind a **writable** receiver.
//!
//! `as_ptr` and `as_mut_ptr` answer the same word; what differs is the receiver
//! rustc's signatures demand — `&self` against `&mut self`. Master answered the
//! mutable one for a `Vec` bound without `mut` and for a `&str`, which compiles a
//! program rustc refuses with E0596 and hands the program a pointer it was never
//! given. That is the direction a corpus of outputs cannot see, so it is pinned
//! here by the code rather than by bytes.
//!
//! Two tests: the writes that must land (native and the `BUSTY_BACKEND=llvm` text
//! arm), and the two refusals, each of which must still carry rustc's E0596.

use std::path::{Path, PathBuf};
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-as-mut-ptr-{}-{name}", std::process::id()));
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

const WRITES_THROUGH: &str = r#"fn main() {
    let mut numbers = vec![1u8, 2, 3, 4];
    let pointer = numbers.as_mut_ptr();
    unsafe {
        *pointer.add(1) = 9;
    }
    println!("{:?}", numbers);

    let mut text = String::from("hey");
    let first = text.as_mut_ptr();
    unsafe {
        *first = b'H';
    }
    println!("{}", text);
}
"#;

const WRITES_THROUGH_STDOUT: &str = "[1, 9, 3, 4]\nHey\n";

#[test]
fn a_writable_binding_writes_through_its_address_on_both_backends() {
    let dir = scratch("writes");
    let (stderr, binary) = build(&dir, "writes", WRITES_THROUGH, false);
    let Some(binary) = binary else { panic!("this build refused a writable `as_mut_ptr`, which rustc reads:\n{stderr}") };
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        WRITES_THROUGH_STDOUT,
        "the native arm did not write through the address (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );

    let (stderr, binary) = build(&dir, "writes-llvm", WRITES_THROUGH, true);
    // The backend needs an assembler — a child `clang`, or the in-process helper
    // this build was not compiled with. Neither is a statement about the word the
    // write landed in, so this test says out loud that it did not run.
    if binary.is_none() && (stderr.contains("no LLVM IR assembler found") || stderr.contains("the `llvm` feature")) {
        eprintln!("no LLVM assembler on this host, so the LLVM arm was not exercised:\n{stderr}");
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let binary = binary.expect("the LLVM arm refused a writable `as_mut_ptr`");
    let ran = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        WRITES_THROUGH_STDOUT,
        "the LLVM arm did not write through the address (stderr: {})",
        String::from_utf8_lossy(&ran.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `Vec` bound without `mut` has no writable place, and rustc answers E0596.
/// Answering the address instead compiles a program rustc refuses.
#[test]
fn as_mut_ptr_on_a_shared_binding_refuses_with_e0596() {
    let dir = scratch("vec");
    let source = r#"fn main() {
    let numbers = vec![1u8, 2, 3];
    let pointer = numbers.as_mut_ptr();
    println!("{:?}", pointer);
}
"#;
    let (stderr, binary) = build(&dir, "vec", source, false);
    assert!(binary.is_none(), "a `&mut self`-only method answered a shared binding");
    assert!(stderr.contains("E0596"), "the refusal is not rustc's E0596:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `&str` is text somebody else owns, so the mutable address is E0596 however
/// the binding's own `mut` reads.
#[test]
fn as_mut_ptr_on_a_shared_str_refuses_with_e0596() {
    let dir = scratch("str");
    let source = r#"fn main() {
    let text: &str = "abc";
    let pointer = text.as_mut_ptr();
    println!("{:?}", pointer);
}
"#;
    let (stderr, binary) = build(&dir, "str", source, false);
    assert!(binary.is_none(), "a `&str` handed out a mutable address");
    assert!(stderr.contains("E0596"), "the refusal is not rustc's E0596:\n{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
