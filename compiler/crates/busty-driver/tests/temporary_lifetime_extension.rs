//! A borrow of a temporary in a `let` initialiser keeps the temporary alive for
//! the binding's scope, read off the allocator.
//!
//! The differential corpus sees the value (`conformance/corpus/expr/
//! temporary_lifetime_extension.rs`) and the drop order, and this gate reads the
//! blocks: a slot the statement releases leaves the binding naming freed words —
//! the program printed an empty string and valgrind saw nothing, because a release
//! here zeroes the words rather than spelling them — while a slot nothing ever
//! releases is a buffer the count at exit can see. Forty rounds make a per-round
//! leak a number rather than a nicety, and the value is read *after* each call that
//! built it has returned, which is the read the rule exists to make safe.
//!
//! It needs valgrind, which the shipped build requires: the checks above it are the
//! corpus's, and their absence fails this test rather than skipping it — a check
//! that cannot be required is not a gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-temporary-extension-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// The whole value (`&make(..)`), a field of it (`&make(..).text`) and an exclusive
/// borrow of it written through (`&mut make(..)`), each read in the statement after
/// the one that built the temporary.
const PROGRAM: &str = r#"
struct Pair {
    text: String,
    n: i64,
}

fn make(n: i64) -> Pair {
    Pair { text: String::from("built"), n }
}

fn main() {
    let mut total = 0;
    let mut round = 0;
    while round < 40 {
        let p = &make(round);
        let t = &make(round).text;
        let m = &mut make(round);
        m.n = m.n + 1;
        total = total + p.n + m.n + t.len() as i64;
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
fn a_let_bound_borrow_of_a_temporary_reads_storage_that_is_still_there() {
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
    assert_eq!(stdout, "1800", "the program printed `{stdout}`");
}
