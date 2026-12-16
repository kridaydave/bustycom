//! An assert's message is a format string, as it is in rustc: `{}`, `{:?}`, an
//! inline `{name}` and a literal `{{` all mean there what they mean in `println!`.
//!
//! This is the wall memchr's `find_raw` stood behind — `debug_assert!(len >=
//! V::BYTES, "haystack has length {}, but must be at least {}", len, V::BYTES)` —
//! where a message carrying a brace was refused, so the values the library's own
//! check prints were a shape this build could not read.
//!
//! The three tests are the three arms a reader needs: a passing check writes
//! nothing and the program runs on, a failing one writes its *formatted* message
//! and ends at rustc's panic status, and `-C debug-assertions=off` compiles the
//! `debug_assert*` checks out of the program, as rustc's release profile does.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-assert-message-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// One program compiled in the test's own directory.
///
/// The child's working directory is the scratch directory and not the test
/// process's, because the compiler writes its object scratch into the working
/// directory (`busty_out.objN/`) and numbers it per invocation: three tests of one
/// process running at once in `cargo test`'s default parallelism then wrote the
/// same `busty_out.objN` paths from three compiles, and `ld` read a truncated or
/// missing object — `failed to set dynamic section sizes: file truncated`, and
/// `cannot find ./busty_out.obj56/busty_out.120.o`. This file is where that was
/// seen, twice in ten runs of the binary, on master as well as on a branch.
fn build(dir: &Path, name: &str, source: &str, flags: &[&str]) -> Output {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("the program is written out");
    let mut command = Command::new(env!("CARGO_BIN_EXE_bustc"));
    command
        .current_dir(dir)
        .arg("--edition")
        .arg("2021")
        .args(flags)
        .arg(&path)
        .arg("-o")
        .arg(dir.join(format!("{name}.out")));
    command.output().expect("this compiler runs")
}

/// Every placeholder shape this build reads, on checks that hold: positional
/// `{}` and `{:?}`, an inline `{name}`, a literal brace, and the `assert_eq!`
/// sibling's message. Nothing is written, so the program's own print is all there is.
const PASSING: &str = r#"
fn main() {
    let len = 40usize;
    let name = "avx2";
    debug_assert!(len >= 32, "haystack has length {}, but must be at least {}", len, 32usize);
    debug_assert!(len >= 32, "vector {name:?} needs {} lanes", 32usize);
    debug_assert_eq!(len, 40, "len was {}", len);
    debug_assert_ne!(len, 41, "len was {} with {{braces}}", len);
    assert!(len >= 32, "assert also formats: {:?}", name);
    println!("{} {} {{literal}}", len, name);
}
"#;

#[test]
fn a_formatted_message_writes_nothing_when_the_check_holds() {
    let dir = scratch("passing");
    let built = build(&dir, "passing.rs", PASSING, &[]);
    assert!(built.status.success(), "the checks compile: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("passing.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "40 avx2 {literal}\n",
        "a passing check writes nothing: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

#[test]
fn a_failed_debug_assert_writes_its_formatted_message() {
    let dir = scratch("failing");
    let source = r#"
fn main() {
    let len = 7usize;
    debug_assert!(len >= 32, "haystack has length {}, but must be at least {}", len, 32usize);
    println!("not reached");
}
"#;
    let built = build(&dir, "failing.rs", source, &[]);
    assert!(built.status.success(), "the failing check still compiles: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("failing.rs.out")).output().expect("the program runs");
    let stderr = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(ran.status.code(), Some(101), "rustc's panic status: {stderr}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "", "the program ends at the check");
    assert!(
        stderr.contains("haystack has length 7, but must be at least 32"),
        "the message carries its placeholder's values: {stderr}"
    );
    assert!(!stderr.contains("not reached"), "the branch after the panic does not run: {stderr}");
}

#[test]
fn the_off_switch_compiles_debug_asserts_out() {
    let dir = scratch("off");
    let source = r#"
fn main() {
    let len = 7usize;
    debug_assert!(len >= 32, "haystack has length {}, but must be at least {}", len, 32usize);
    debug_assert!(false, "never {}", 1);
    debug_assert_eq!(1, 2, "nor {}", 2);
    println!("after");
}
"#;
    let built = build(&dir, "off.rs", source, &["-C", "debug-assertions=off"]);
    assert!(built.status.success(), "the program compiles: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("off.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "after\n",
        "no check runs: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "no check fires");

    let dir = scratch("on");
    let built = build(&dir, "on.rs", source, &["-C", "debug-assertions=on"]);
    assert!(built.status.success(), "the same program compiles: {}", String::from_utf8_lossy(&built.stderr));
    let ran = Command::new(dir.join("on.rs.out")).output().expect("the program runs");
    assert_eq!(ran.status.code(), Some(101), "and the first check fires: {}", String::from_utf8_lossy(&ran.stderr));
}
