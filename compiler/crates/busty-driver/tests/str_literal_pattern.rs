//! A `&str` literal is a pattern, and the test it makes is the byte comparison
//! `==` makes between two `&str`s.
//!
//! `proc-macro2`'s `ident_any` writes `match sym { "_" | "super" | "self" |
//! "Self" | "crate" => return Err(Reject), _ => {} }` — a keyword check every
//! lexer has a form of — and this build answered it with `BUSTY002 the pattern
//! `"_"` is not implemented in this build`. The corpus sees the behaviour
//! (`conformance/corpus/str/str_literal_pattern.rs`); this gate reads the answers
//! themselves, because a test that is always true, or that compares only the
//! first the bytes, still prints a plausible line and only a case that *must not*
//! match catches it.
//!
//! So the program names the near misses beside the hits: `"supe"` and `"superx"`
//! share a prefix with `"super"` and a length test has to reject them, an empty
//! text is no keyword, and `"r#"` is the raw-identifier spelling `ident_any` keys
//! on. The expected bytes below are `rustc`'s, taken by running the same source.
//!
//! The refusals stay reachable: a text literal against a `String` is rustc's
//! `E0308` rather than a silent match, and a byte string is still a pattern this
//! build does not have, refused by name.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-str-pattern-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// `ident_any`'s keyword table, with the near misses that only a full byte
/// comparison rejects.
const PROGRAM: &str = r#"
fn classify(sym: &str) -> i64 {
    match sym {
        "_" | "super" | "self" | "Self" | "crate" => 0,
        "r#" | "br" => 1,
        _ => 2,
    }
}

fn main() {
    println!("{} {} {} {}", classify("_"), classify("Self"), classify("crate"), classify("if"));
    println!("{} {} {}", classify("supe"), classify("superx"), classify(""));
    println!("{} {}", classify("r#"), classify("br"));

    let text = "b";
    if let "a" | "b" = text {
        println!("ab");
    } else {
        println!("neither");
    }

    let held: Option<&str> = Some("q");
    match held {
        Some("q") => println!("q"),
        Some(_) => println!("other"),
        None => println!("none"),
    }

    let tab = "a\tb";
    match tab {
        "a\tb" => println!("tab"),
        _ => println!("not tab"),
    }
}
"#;

fn build(dir: &Path, name: &str, source: &str) -> std::process::Output {
    let path = dir.join(name);
    std::fs::write(&path, source).expect("the program is written out");
    Command::new(env!("CARGO_BIN_EXE_bustc"))
        .arg(&path)
        .arg("-o")
        .arg(dir.join(format!("{name}.out")))
        .output()
        .expect("this compiler runs")
}

#[test]
fn a_text_literal_pattern_compares_the_whole_text() {
    let dir = scratch("run");
    let built = build(&dir, "main.rs", PROGRAM);
    assert!(
        built.status.success(),
        "the compiler refused the program: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "0 0 0 2\n2 2 2\n1 1\nab\nq\ntab\n",
        "a hit is 0, `br` 1 and every near miss 2: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

#[test]
fn a_text_pattern_against_a_string_is_a_mismatch() {
    let dir = scratch("string");
    let built = build(
        &dir,
        "string.rs",
        r#"
fn main() {
    let owned = String::from("a");
    match owned {
        "a" => println!("a"),
        _ => println!("other"),
    }
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "a `String` is not a `&str` pattern: {stderr}");
    assert!(stderr.contains("error[E0308]"), "the mismatch carries its code: {stderr}");
    assert!(stderr.contains("found `&str`"), "the answer names what the pattern is: {stderr}");
}

#[test]
fn a_byte_string_pattern_still_refuses_by_name() {
    let dir = scratch("bytes");
    let built = build(
        &dir,
        "bytes.rs",
        r#"
fn main() {
    let text = "x";
    match text {
        b"x" => println!("bytes"),
        _ => println!("other"),
    }
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "a byte-string pattern is still refused: {stderr}");
    assert!(
        stderr.contains("error[BUSTY002]") && stderr.contains("the pattern"),
        "refused by code and by the construct it names: {stderr}"
    );
}
