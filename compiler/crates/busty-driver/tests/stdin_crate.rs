//! A crate piped in on standard input is a crate like any other.
//!
//! `bustc -` reads the root from stdin and names it `<stdin>`. Two prelude
//! decisions ask what the crate wrote — whether it reaches `Rc`/`Weak`, and whether
//! it names a prelude item at all — and a word scan that skipped file names starting
//! with `<` read no text for such a crate, so `Rc` was invisible to it: the floor
//! spliced neither `std::rc` nor the `alloc::rc` re-export that names it, and a
//! program that compiled from a file was refused with `an import of std::rc is not
//! implemented` when the same bytes arrived on stdin. The answer comes from the
//! crate's files (`crate_files`), not from a name it does not have.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile `source` arriving on stdin, answering the error text when it fails.
fn compile_from_stdin(source: &str, out: &PathBuf) -> Result<(), String> {
    let mut child = Command::new(bustc())
        .args(["--crate-name", "stdin_crate", "--edition", "2021", "-o"])
        .arg(out)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("this compiler runs");
    child.stdin.take().expect("a stdin pipe").write_all(source.as_bytes()).expect("the crate's text");
    let done = child.wait_with_output().expect("this compiler finishes");
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

#[test]
fn a_crate_from_stdin_that_names_rc_compiles_and_runs() {
    let dir = std::env::temp_dir().join(format!("busty-stdin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let out = dir.join("stdin_rc");
    let source = "use std::rc::Rc;\nfn main() {\n    let r = Rc::new(7u64);\n    println!(\"count={}\", Rc::strong_count(&r));\n}\n";
    let built = compile_from_stdin(source, &out);
    if let Err(stderr) = &built {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("a crate from stdin that names `Rc` was refused:\n{stderr}");
    }
    let ran = Command::new(&out).output().expect("the linked binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ran.status.success(), "the binary did not exit cleanly");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "count=1\n");
}

/// The control: a crate from stdin that names no `Rc` still compiles, so the scan
/// answering `true` for the case above did not become a scan that answers `true`
/// always.
#[test]
fn a_crate_from_stdin_that_names_no_rc_still_compiles() {
    let dir = std::env::temp_dir().join(format!("busty-stdin-plain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let out = dir.join("stdin_plain");
    let built = compile_from_stdin("fn main() { println!(\"plain\"); }\n", &out);
    if let Err(stderr) = &built {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("a crate from stdin that names no `Rc` was refused:\n{stderr}");
    }
    let ran = Command::new(&out).output().expect("the linked binary runs");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "plain\n");
}
