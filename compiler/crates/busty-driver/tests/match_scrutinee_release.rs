//! A `match` on a call-shaped scrutinee releases the temporary it built, read off
//! the allocator.
//!
//! The differential corpus sees the drop order (`conformance/corpus/expr/
//! match_scrutinee_temp_release.rs`), and this gate reads the blocks: a temporary a
//! `match` takes a whole value into was never registered for release, so every
//! round of `match make() { Sink { name: _, inner: _ } => .. }` lost one buffer,
//! and stdout alone cannot say whether the buffer came back. The `let` form is the
//! control in the same program — it was already clean through the statement
//! temporary's own release, and a fix that freed the `match`'s temporary twice
//! would trip this run as an invalid free instead of as a count.
//!
//! It needs valgrind, which the shipped build requires: the checks above it are the
//! corpus's, and their absence fails this test rather than skipping it — a check
//! that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-match-scrutinee-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The program under test: a call-shaped scrutinee matched by a read-only pattern,
/// by a wildcard and by an enum's payload, beside the `let` control, each round
/// building a `String` and a `Vec` that no pattern binds.
const PROGRAM: &str = r#"
enum Payload {
    Slot(String),
    Empty,
}

fn make_payload(n: i64) -> Payload {
    match n {
        0 => Payload::Empty,
        _ => Payload::Slot(String::from("payload")),
    }
}

struct Sink {
    name: String,
    bytes: Vec<u8>,
    tag: i64,
}

fn make(n: i64) -> Sink {
    let mut bytes: Vec<u8> = Vec::with_capacity(3);
    bytes.push(1);
    bytes.push(2);
    bytes.push(3);
    Sink { name: String::from("payload"), bytes, tag: n }
}

fn main() {
    let mut total = 0;
    let mut round = 0;
    while round < 40 {
        let tag = match make(round) {
            Sink { name: _, bytes: _, tag: t } => t,
        };
        total = total + tag;
        match make(round) {
            _ => total = total + 1,
        }
        match make_payload(round) {
            Payload::Slot(_) => total = total + 1,
            Payload::Empty => {}
        }
        let sink = make(round);
        let Sink { name: _, bytes: _, tag: _ } = sink;
        total = total + 1;
        round = round + 1;
    }
    println!("{}", total);
}
"#;

fn compile(dir: &Path) -> PathBuf {
    let source = dir.join("main.rs");
    std::fs::write(&source, PROGRAM).expect("the program is written out");
    let binary = dir.join("main");
    let built = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&source)
        .arg("-o")
        .arg(&binary)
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
fn a_match_on_a_temporary_scrutinee_gives_the_value_back() {
    let dir = scratch("leak");
    let binary = compile(&dir);
    let ran = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=99")
        .arg(&binary)
        .output()
        .expect(
            "valgrind runs: this test reads the allocator's own accounting, and stdout cannot see a free",
        );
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
    assert_eq!(stdout, "899", "the program printed `{stdout}`");
}
