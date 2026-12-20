//! A field of a temporary read through a method's receiver releases **once**, at
//! the end of the statement, in declaration order.
//!
//! stdout cannot see a `free`, and the shape this pins failed in both directions at
//! once: the read was lowered as a move, so the vector's words were copied into a
//! temporary of the statement's own and its elements went back to the allocator
//! before the parent's `id` field — a wrong order in the bytes — while the parent's
//! slot was emptied for a field the parent still had to release. A releasing copy
//! of a field the temporary still owns is a `free` of memory the parent gives back,
//! which is silent in every signal but the allocator's own.
//!
//! So this is a gate of its own: the program runs the three shapes (a temporary's
//! field read through a method's receiver, the same field taken by value on a parent
//! that is not `Drop`, and a parent with a destructor of its own) over forty rounds,
//! once under `bustc` and once under `rustc`, and valgrind then reads `allocs ==
//! frees`, nothing in use at exit, and no invalid access. It needs valgrind, which
//! the shipped build requires: the checks above it are the corpus's, and their
//! absence fails this test rather than skipping it.

use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = r#"
struct Id {
    n: u8,
    text: String,
}

impl Drop for Id {
    fn drop(&mut self) {
        println!("drop {} {}", self.n, self.text.len());
    }
}

struct Grp {
    id: Id,
    args: Vec<Id>,
}

struct Owned {
    id: Id,
    args: Vec<Id>,
}

impl Drop for Owned {
    fn drop(&mut self) {
        println!("own {}", self.id.n);
    }
}

fn make(k: u8) -> Grp {
    Grp {
        id: Id { n: k, text: String::from("head") },
        args: vec![
            Id { n: 1, text: String::from("one") },
            Id { n: 2, text: String::from("two") },
            Id { n: 3, text: String::from("three") },
        ],
    }
}

fn make_owned() -> Owned {
    Owned {
        id: Id { n: 8, text: String::from("held") },
        args: vec![
            Id { n: 5, text: String::from("five") },
            Id { n: 6, text: String::from("six") },
        ],
    }
}

fn main() {
    let mut total: i64 = 0;
    let mut round: i64 = 0;
    while round < 40 {
        total = total + make(4).args.len() as i64;
        let moved = make(4).args;
        total = total + moved.len() as i64;
        total = total + make_owned().args.len() as i64;
        round = round + 1;
    }
    println!("{}", total);
}
"#;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-temporary-field-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn compile(compiler: &Path, name: &str) -> PathBuf {
    let dir = scratch(name);
    let source = dir.join("main.rs");
    std::fs::write(&source, PROGRAM).expect("the program is written out");
    let binary = dir.join("main");
    let built = Command::new(compiler).arg(&source).arg("-o").arg(&binary).output().expect("the compiler runs");
    assert!(
        built.status.success(),
        "{} refused the program: {}",
        compiler.display(),
        String::from_utf8_lossy(&built.stderr)
    );
    binary
}

fn run(binary: &Path) -> String {
    let ran = Command::new(binary).output().expect("the program runs");
    assert!(
        ran.status.success(),
        "the program exited {:?}: {}",
        ran.status.code(),
        String::from_utf8_lossy(&ran.stderr)
    );
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// One line of valgrind's summary, or a panic naming what it read instead.
fn summary<'a>(text: &'a str, label: &str) -> &'a str {
    text.lines()
        .find(|line| line.contains(label))
        .unwrap_or_else(|| panic!("valgrind printed no `{label}`:\n{text}"))
}

fn count(usage: &str, before: &str, after: &str) -> u64 {
    usage
        .split(before)
        .nth(1)
        .and_then(|rest| rest.split(after).next())
        .and_then(|value| value.replace(',', "").parse().ok())
        .unwrap_or_else(|| panic!("no count between `{before}` and `{after}` in `{usage}`"))
}

#[test]
fn a_field_of_a_temporary_is_released_once_by_its_parent() {
    let ours = compile(&PathBuf::from(env!("CARGO_BIN_EXE_bustc")), "ours");
    let theirs = compile(Path::new("rustc"), "theirs");
    let printed = run(&ours);
    assert_eq!(printed, run(&theirs), "the drop order is rustc's, in the bytes as well as in the count");

    let ran = Command::new("valgrind")
        .arg("--leak-check=full")
        .arg("--error-exitcode=99")
        .arg(&ours)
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
    let allocations = count(usage, "total heap usage: ", " allocs,");
    let frees = count(usage, " allocs, ", " frees,");
    assert_eq!(
        allocations, frees,
        "the program allocated {allocations} blocks and freed {frees}: {usage}"
    );
    assert!(
        summary(&report, "in use at exit:").contains("0 bytes in 0 blocks"),
        "nothing may be in use at exit: {}",
        summary(&report, "in use at exit:")
    );
    assert!(
        report.contains("All heap blocks were freed -- no leaks are possible")
            || report
                .lines()
                .any(|line| line.contains("definitely lost:") && line.contains("0 bytes in 0 blocks")),
        "a buffer is lost:\n{report}"
    );
    assert_eq!(printed.lines().last(), Some("320"), "the program printed `{printed}`");
}
