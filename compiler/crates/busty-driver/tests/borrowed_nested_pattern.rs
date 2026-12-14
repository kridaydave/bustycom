//! A nested pattern over a *borrowed* option binds the payload instead of copying it,
//! read off the allocator.
//!
//! The corpus sees the behaviour (`conformance/corpus/items/nested_pattern_through_ref.rs`
//! and its two-read sibling), and this gate reads the blocks: an arm that copies the
//! payload into a local typed by value is a second owner of what the option behind
//! the borrow still owns. That shows up two ways, and only one of them is visible in
//! stdout — the copy is *freed* where the arm ends (a double free on the next read of
//! the option), or it is not freed at all (a leak, and stdout is identical to
//! rustc's). This asserts both: valgrind's exit status catches the invalid access and
//! the alloc/free counts catch the leak, so an implementation that copies the payload
//! and is careful not to free it still fails here.
//!
//! The `match` over an owned option beside it is the control: that one *moves* the
//! payload into its binding and must still give every buffer back exactly once.
//!
//! It needs valgrind, which the shipped build requires: the checks above it are the
//! corpus's, and their absence fails this test rather than skipping it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-borrowed-nested-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The program under test: a struct with a `String` field, matched by a nested
/// pattern through a reference and then read again twice — once over the borrowed
/// option and once by taking it — with the owned `match` as the control. Every round
/// builds two `String`s and a `Vec`, so a leak or a double free is a count and not a
/// coincidence.
const PROGRAM: &str = r#"
struct Payload {
    name: String,
    bytes: Vec<u8>,
}

fn make(round: i64) -> Payload {
    let mut bytes: Vec<u8> = Vec::with_capacity(3);
    bytes.push(1);
    bytes.push(2);
    bytes.push(3);
    let mut name = String::from("deep");
    if round % 2 == 1 {
        name.push('!');
    }
    Payload { name, bytes }
}

fn main() {
    let mut total = 0;
    let mut round = 0;
    while round < 20 {
        let held: Option<Payload> = Some(make(round));
        match &held {
            Some(Payload { name, .. }) => total = total + name.len() as i64,
            None => total = total - 1,
        }
        match &held {
            Some(p) => total = total + p.name.len() as i64 + p.bytes.len() as i64,
            None => total = total - 1,
        }
        match &held {
            Some(Payload { bytes, .. }) => total = total + bytes.len() as i64,
            None => total = total - 1,
        }
        match held {
            Some(p) => total = total + p.name.len() as i64 + p.bytes.len() as i64,
            None => total = total - 1,
        }
        round = round + 1;
    }
    println!("{}", total);
}
"#;

fn compile(dir: &Path) -> PathBuf {
    let source = dir.join("main.rs");
    std::fs::write(&source, PROGRAM).expect("the program is written");
    let binary = dir.join("program");
    let built = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg("-o")
        .arg(&binary)
        .arg(&source)
        .output()
        .expect("this compiler runs");
    assert!(
        built.status.success(),
        "the compiler refused the program: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    binary
}

/// One line of valgrind's summary, or a panic naming what it read instead.
fn summary<'a>(text: &'a str, label: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(label))
        .unwrap_or_else(|| panic!("valgrind printed no `{label}`:\n{text}"))
}

#[test]
fn a_borrowed_nested_pattern_gives_every_buffer_back_once() {
    let dir = scratch("leak");
    let binary = compile(&dir);
    let ran = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=99")
        .arg(&binary)
        .output()
        .expect("valgrind runs: this test reads the allocator's own accounting, and stdout cannot see a free");
    let report = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!(
        ran.status.code(),
        Some(0),
        "valgrind reported a leak or an invalid access:\n{report}"
    );
    let usage = summary(&report, "total heap usage:");
    let allocations: u64 = usage
        .split("total heap usage: ")
        .nth(1)
        .and_then(|rest| rest.split(" allocs,").next())
        .and_then(|count| count.replace(',', "").parse().ok())
        .unwrap_or_else(|| panic!("no alloc count in `{usage}`"));
    let frees: u64 = usage
        .split(" allocs, ")
        .nth(1)
        .and_then(|rest| rest.split(" frees,").next())
        .and_then(|count| count.replace(',', "").parse().ok())
        .unwrap_or_else(|| panic!("no free count in `{usage}`"));
    assert_eq!(
        allocations, frees,
        "the program allocated {allocations} blocks and freed {frees}: {usage}"
    );
    assert!(
        summary(&report, "in use at exit:").contains("0 bytes in 0 blocks"),
        "nothing may be in use at exit: {}",
        summary(&report, "in use at exit:")
    );
    let stdout = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
    assert_eq!(stdout, "450", "the program printed `{stdout}`");
}
