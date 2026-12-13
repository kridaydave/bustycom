//! A `Vec<String>` releases every element's buffer, read off the allocator.
//!
//! The differential corpus compares stdout, and stdout cannot see a `free`: a
//! `Vec<String>` whose elements were never released prints exactly the bytes rustc
//! prints, which is why this gate is a second one rather than a corpus case. It
//! builds N vectors of N strings, drops them, and reads valgrind's own accounting —
//! `allocs == frees`, nothing in use at exit, `definitely lost: 0` — because the
//! failure this catches is silent in every other signal.
//!
//! Two shapes are covered, and both leaked on master (2 bytes per element, one
//! allocation each): a `Vec<String>` built by `push` and dropped at the end of the
//! scope, and one dropped by `clear` and reused, plus an array of `String`s and a
//! vector in a struct's field, which are the other two places an element's buffer
//! goes back.
//!
//! It needs valgrind, which the shipped build requires: the checks above it are the
//! corpus's, and their absence fails this test rather than skipping it — a check
//! that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-vec-string-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The program under test: N rounds, each building a vector of N strings and
/// dropping it, beside the three other shapes an element's buffer goes back from.
const PROGRAM: &str = r#"
struct Shelf {
    names: Vec<String>,
}

fn fill(n: i64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < n {
        out.push("element".to_string());
        i = i + 1;
    }
    out
}

fn main() {
    let mut total = 0;
    let mut round = 0;
    while round < 40 {
        let mut batch: Vec<String> = Vec::new();
        let mut i = 0;
        while i < 40 {
            batch.push("payload".to_string());
            i = i + 1;
        }
        total = total + batch.len() as i64;
        let mut reused: Vec<String> = fill(3);
        reused.clear();
        reused.push("after-clear".to_string());
        total = total + reused.len() as i64;
        let fixed: [String; 2] = [String::from("left"), "right".to_string()];
        total = total + fixed.len() as i64;
        let shelf = Shelf { names: fill(2) };
        total = total + shelf.names.len() as i64;
        let empty: Vec<String> = Vec::new();
        total = total + empty.len() as i64;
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
fn a_vector_of_strings_gives_every_element_back() {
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
    // A run that gave every block back says so in one line and prints no leak
    // summary at all; a run that leaked prints one. Both are read here, so the
    // assertion holds whichever shape valgrind's report takes.
    let gave_everything_back = report.contains("All heap blocks were freed -- no leaks are possible");
    let nothing_lost = report
        .lines()
        .any(|line| line.contains("definitely lost:") && line.contains("0 bytes in 0 blocks"));
    assert!(
        summary(&report, "in use at exit:").contains("0 bytes in 0 blocks"),
        "nothing may be in use at exit: {}",
        summary(&report, "in use at exit:")
    );
    assert!(
        gave_everything_back || nothing_lost,
        "an element's buffer is lost:\n{report}"
    );
    let stdout = String::from_utf8_lossy(&ran.stdout).trim().to_owned();
    assert_eq!(stdout, "1800", "the program printed `{stdout}`");
}
