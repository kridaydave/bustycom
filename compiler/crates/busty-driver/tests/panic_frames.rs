//! A panic's frame, byte for byte against rustc 1.99.
//!
//! rustc writes three parts on stderr: `thread 'main' (<tid>) panicked at
//! <file>:<line>:<col>:` on a line of its own, the message, and the backtrace
//! note. The message was this build's long before the frame was: a program that
//! asserted wrote its words and no place, so a reader had to be told which line
//! of a library failed. These are the four shapes a program panics in — `assert!`,
//! an explicit `panic!`, an index read and a subslice — each compiled and run by
//! both compilers and compared on the frame.
//!
//! The thread id is the process id, so two runs never print the same bytes; the
//! comparison masks it and nothing else. The location is part of the contract, so
//! a column that is off by one fails here.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-panic-frames-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("ours")).expect("a scratch directory");
    std::fs::create_dir_all(dir.join("theirs")).expect("a scratch directory");
    dir
}

/// Compile one program with this build. The edition is spelled out on both arms:
/// a program compiled without one is 2015, where the same text can mean something
/// else. The source is `dir/<name>.rs` and the compiler runs inside `dir`, so the
/// frame names the file the same way rustc's does below.
fn compile(program: &str, dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(format!("{name}.rs"));
    std::fs::write(&path, program).expect("the program is written out");
    let out = dir.join("program");
    let built = Command::new(env!("CARGO_BIN_EXE_bustc"))
        .current_dir(dir)
        .arg("--edition")
        .arg("2021")
        .arg(format!("{name}.rs"))
        .arg("-o")
        .arg(&out)
        .output()
        .expect("this compiler runs");
    assert!(
        built.status.success(),
        "`{name}` compiles: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    out
}

/// The same program through the toolchain's own rustc, in a directory of its own
/// so the two compilers write the same file name.
fn reference(program: &str, dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(format!("{name}.rs"));
    std::fs::write(&path, program).expect("the program is written out");
    let out = dir.join("program");
    let built = Command::new("rustc")
        .current_dir(dir)
        .arg("--edition")
        .arg("2021")
        .arg(format!("{name}.rs"))
        .arg("-o")
        .arg(&out)
        .output()
        .expect("rustc runs");
    assert!(
        built.status.success(),
        "rustc compiles `{name}`: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    out
}

fn run(binary: &Path) -> Output {
    Command::new(binary).output().expect("the program runs")
}

/// The frame with the thread id masked: `thread 'main' (1234) panicked at
/// a.rs:4:5:` becomes `thread 'main' (<tid>) panicked at a.rs:4:5:`. The id is the
/// process's, so no two runs of either compiler agree on it and nothing else in
/// the frame varies.
fn masked(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        match line.strip_prefix("thread '") {
            Some(rest) => {
                out.push_str("thread '");
                out.push_str(&mask_thread_id(rest));
            }
            None => out.push_str(line),
        }
    }
    out
}

fn mask_thread_id(rest: &str) -> String {
    // `main' (4055) panicked at …`: the id is the run that printed it.
    let Some((name, tail)) = rest.split_once("' (") else { return rest.to_owned() };
    let Some((id, after)) = tail.split_once(')') else { return rest.to_owned() };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return rest.to_owned();
    }
    format!("{name}' (<tid>){after}")
}

/// The first line that says something: the frame a panic opened with.
fn frame_line(stderr: &[u8]) -> String {
    masked(stderr).lines().find(|line| !line.trim().is_empty()).unwrap_or_default().to_owned()
}

/// The last one: the backtrace note.
fn note_line(stderr: &[u8]) -> String {
    masked(stderr).lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default().to_owned()
}

/// What a case's message is: rustc's own, byte for byte, or a prefix both
/// compilers agree on.
///
/// `assert!(condition)` is the prefix: rustc writes `assertion failed: <the
/// condition's own text>` and this build writes `assertion failed`. The words
/// before the colon are rustc's, and appending the rest is a message this thread
/// does not move — the span a frame reports is.
enum Message<'a> {
    Exact(&'a str),
    Prefix(&'a str),
}

/// One case: the same program through both compilers, compared on the frame, the
/// note and the exit status. `frame` is pinned as a literal, so a change to the
/// shape fails the test even where both compilers agree.
fn same_frame(program: &str, name: &str, frame: &str, message: Message<'_>) {
    let dir = scratch(name);
    let ours = run(&compile(program, &dir.join("ours"), name));
    let theirs = run(&reference(program, &dir.join("theirs"), name));
    assert_eq!(ours.status.code(), Some(101), "rustc's panic status: {}", String::from_utf8_lossy(&ours.stderr));
    assert_eq!(ours.status.code(), theirs.status.code(), "the status is rustc's");
    assert_eq!(frame_line(&ours.stderr), frame_line(&theirs.stderr), "the frame is rustc's");
    assert_eq!(note_line(&ours.stderr), note_line(&theirs.stderr), "the note is rustc's");
    assert_eq!(frame_line(&ours.stderr), frame.trim_start_matches('\n'), "the frame names the place");
    assert_eq!(
        note_line(&ours.stderr),
        "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        "and closes it"
    );
    let ours = masked(&ours.stderr);
    let theirs = masked(&theirs.stderr);
    match message {
        Message::Exact(expected) => {
            assert_eq!(ours, theirs, "stderr is rustc's, byte for byte");
            assert!(ours.contains(&format!("\n{expected}\n")), "the message is rustc's: {ours:?}");
        }
        Message::Prefix(prefix) => {
            assert!(ours.contains(&format!("\n{prefix}")), "the message is {prefix:?}: {ours:?}");
            assert!(theirs.contains(&format!("\n{prefix}")), "and rustc's starts the same way: {theirs:?}");
        }
    }
}

#[test]
fn an_assert_names_the_line_it_failed_on() {
    same_frame(
        "fn main() {\n    let n = 3;\n    assert!(n < 2);\n}\n",
        "assert",
        "thread 'main' (<tid>) panicked at assert.rs:3:5:",
        Message::Prefix("assertion failed"),
    );
}

#[test]
fn an_explicit_panic_names_its_own_call() {
    same_frame(
        "fn main() {\n    panic!(\"boom 3\");\n}\n",
        "panic",
        "thread 'main' (<tid>) panicked at panic.rs:2:5:",
        Message::Exact("boom 3"),
    );
}

#[test]
fn an_index_out_of_bounds_names_the_bracket() {
    same_frame(
        "fn main() {\n    let v = vec![1, 2];\n    let i = 5;\n    let x = v[i];\n    println!(\"{}\", x);\n}\n",
        "index",
        "thread 'main' (<tid>) panicked at index.rs:4:14:",
        Message::Exact("index out of bounds: the len is 2 but the index is 5"),
    );
}

#[test]
fn a_subslice_out_of_range_names_the_bracket() {
    same_frame(
        "fn main() {\n    let v = vec![1, 2];\n    let lo = 5usize;\n    let s = &v[lo..9];\n    println!(\"{}\", s.len());\n}\n",
        "slice",
        "thread 'main' (<tid>) panicked at slice.rs:4:15:",
        Message::Exact("range start index 5 out of range for slice of length 2"),
    );
}

/// A message this build formats into a sink is written when the sink flushes, so
/// the frame has to be out before it and the note after it — the one shape whose
/// parts are separate statements.
#[test]
fn a_formatted_message_keeps_the_frame_around_it() {
    same_frame(
        "fn main() {\n    let n = 3;\n    let v = vec![1];\n    assert!(n < 2, \"n is {} and len {}\", n, v.len());\n}\n",
        "formatted",
        "thread 'main' (<tid>) panicked at formatted.rs:4:5:",
        Message::Exact("n is 3 and len 1"),
    );
}
