//! A `Vec<Vec<T>>` gives every inner block back.
//!
//! The differential corpus compares stdout, and stdout cannot see a `free`: an
//! outer vector whose elements were never released prints exactly the bytes rustc
//! prints. This is the second gate, and it reads valgrind's own accounting —
//! `allocs == frees`, nothing in use at exit — because the failure it catches is
//! silent in every other signal.
//!
//! Two nested shapes are covered, and both leak on a build without the element
//! release: an outer vector of inner vectors built by `push` and dropped at the end
//! of the scope, and one whose element's own element owns a buffer
//! (`Vec<Vec<String>>`, so the release has to reach two levels down), plus an inner
//! vector moved in by `extend` and a row's length read through the outer address.
//!
//! It needs valgrind, which the shipped build requires: the checks above it are the
//! corpus's, and their absence fails this test rather than skipping it — a check
//! that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-vec-of-vec-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The program under test: rounds of outer vectors whose elements are vectors,
/// each round dropped, beside the moved-in and two-level shapes.
const PROGRAM: &str = r#"
struct Shelf {
    rows: Vec<Vec<i64>>,
}

fn fill(n: i64) -> Vec<Vec<i64>> {
    let mut out: Vec<Vec<i64>> = Vec::new();
    let mut i = 0;
    while i < n {
        let mut row: Vec<i64> = Vec::new();
        row.push(i);
        row.push(i);
        out.push(row);
        i = i + 1;
    }
    out
}

fn main() {
    let mut total = 0;
    let mut round = 0;
    while round < 40 {
        let mut batch: Vec<Vec<i64>> = Vec::new();
        let mut i = 0;
        while i < 40 {
            let mut row: Vec<i64> = Vec::new();
            row.push(1);
            row.push(2);
            row.push(3);
            batch.push(row);
            i = i + 1;
        }
        total = total + batch.len() as i64;
        let mut more: Vec<Vec<i64>> = Vec::new();
        more.push(vec![7, 8]);
        batch.extend(more);
        total = total + batch.len() as i64;
        let shelf = Shelf { rows: fill(3) };
        let mut walked = 0;
        for row in &shelf.rows {
            walked = walked + row.len() as i64;
        }
        total = total + walked;
        let mut text: Vec<Vec<String>> = Vec::new();
        let mut words: Vec<String> = Vec::new();
        words.push("alpha".to_string());
        words.push("beta".to_string());
        text.push(words);
        total = total + text[0].len() as i64;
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
fn a_vector_of_vectors_gives_every_inner_block_back() {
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
    let count = |label: &str| -> u64 {
        usage
            .split(label)
            .nth(1)
            .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit() && c != ',').next())
            .map(|digits| digits.replace(',', ""))
            .and_then(|digits| digits.parse().ok())
            .unwrap_or_else(|| panic!("no count for `{label}` in `{usage}`"))
    };
    let allocations = count("total heap usage: ");
    let frees = count(" allocs, ");
    assert_eq!(
        allocations, frees,
        "the program allocated {allocations} blocks and freed {frees}: {usage}"
    );
    let gave_everything_back = report.contains("All heap blocks were freed -- no leaks are possible");
    let nothing_lost = report
        .lines()
        .any(|line| line.contains("definitely lost:") && line.contains("0 bytes in 0 blocks"));
    assert!(
        gave_everything_back || nothing_lost,
        "valgrind reports blocks that outlived the program:\n{report}"
    );
    let printed = Command::new(&binary).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&printed.stdout).trim(),
        "3560",
        "the program's own answer, which rustc prints for the same source"
    );
}
