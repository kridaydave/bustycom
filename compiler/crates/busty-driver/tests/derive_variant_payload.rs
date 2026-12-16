//! A derive's *variant* payload is cloned, printed and refused by the same rules a
//! struct's field is.
//!
//! `#[derive(Clone)]` on clap_builder's `enum Message { Raw(String), ... }`
//! (`error/mod.rs:856`) was refused with "this build binds a payload through a
//! reference by copying it, so only a copied type can be cloned there" — while
//! `struct Raw(String)` with the same derive cloned fine. The enum path asked
//! whether the payload was `Copy`; the struct path asked `clone_value`, which
//! answers a `String` as its view and a container from the place behind it. The
//! enum now asks the same function, so the two shapes agree.
//!
//! `#[derive(Debug)]` had the same split one level over: its enum path's guard was
//! `binds_through_ref`, so a `Raw(String)` payload was refused before the printer
//! saw it, and `debug_check` — the struct path's question — was never asked. It is
//! asked now, and the payload prints through the `&payload` the pattern bound.
//! `Option<String>` payloads needed the walk to borrow the option before matching
//! it: matching a borrowed field by value is `E0507` for every payload that is not
//! `Copy`, which the struct path already knew (`clone_value`'s own `Option` arm
//! borrows first).
//!
//! What must still refuse is the payload whose type genuinely is not `Clone`, and
//! it still does: the derive asks the payload's own `Clone` and the program's call
//! is the one that fails.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile one program out of tree; answer (compile status, program status, program
/// stdout, compile stderr).
fn compile(source: &str, name: &str) -> (Option<i32>, Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-variant-payload-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let stderr = String::from_utf8_lossy(&compiled.stderr).into_owned();
    if compiled.status.code() != Some(0) {
        return (compiled.status.code(), None, String::new(), stderr);
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    (
        compiled.status.code(),
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        stderr,
    )
}

/// Every payload shape a variant can carry that owns something, cloned and then
/// printed from the value the clone came from: the clone copies, it does not take.
#[test]
fn a_variant_payload_that_owns_a_buffer_is_cloned() {
    const SOURCE: &str = r#"
#[derive(Clone)]
enum Message {
    Raw(String),
    Words(Vec<String>),
    Maybe(Option<String>),
    Empty,
}

fn main() {
    let raw = Message::Raw(String::from("raw"));
    match raw.clone() {
        Message::Raw(s) => println!("{} {}", s, s.len()),
        _ => println!("other"),
    }
    match raw {
        Message::Raw(s) => println!("original {}", s),
        _ => println!("other"),
    }
    let words = Message::Words(vec![String::from("a"), String::from("bc")]);
    match words.clone() {
        Message::Words(w) => println!("{} {}", w.len(), w[1]),
        _ => println!("other"),
    }
    let maybe = Message::Maybe(Some(String::from("m")));
    match maybe.clone() {
        Message::Maybe(Some(s)) => println!("{}", s),
        Message::Maybe(None) => println!("none"),
        _ => println!("other"),
    }
    match Message::Empty.clone() {
        Message::Empty => println!("empty"),
        _ => println!("other"),
    }
}
"#;
    let (status, program, stdout, stderr) = compile(SOURCE, "clone");
    assert_eq!(status, Some(0), "the derive's impl is written: {stderr}");
    assert_eq!(program, Some(0), "the program runs: {stderr}");
    assert_eq!(stdout, "raw 3\noriginal raw\n2 bc\nm\nempty\n");
}

/// The `Debug` half over the same payloads, in rustc's own bytes.
#[test]
fn a_variant_payload_is_printed_through_its_own_debug() {
    const SOURCE: &str = r#"
#[derive(Debug)]
struct Named {
    n: u32,
}

#[derive(Debug)]
enum Message {
    Raw(String),
    Words(Vec<u32>),
    Maybe(Option<String>),
    Pair(u8, &'static str),
    Inner(Named),
}

fn main() {
    println!("{:?}", Message::Raw(String::from("hi")));
    println!("{:?}", Message::Words(vec![1, 2, 3]));
    println!("{:?}", Message::Maybe(Some(String::from("s"))));
    println!("{:?}", Message::Maybe(None));
    println!("{:?}", Message::Pair(7, "z"));
    println!("{:?}", Message::Inner(Named { n: 5 }));
    let held = Message::Raw(String::from("still here"));
    println!("{:?}", held);
    println!("{:?}", held);
}
"#;
    let (status, program, stdout, stderr) = compile(SOURCE, "debug");
    assert_eq!(status, Some(0), "the payload's own `Debug` is reached: {stderr}");
    assert_eq!(program, Some(0), "the program runs: {stderr}");
    assert_eq!(
        stdout,
        "Raw(\"hi\")\nWords([1, 2, 3])\nMaybe(Some(\"s\"))\nMaybe(None)\nPair(7, \"z\")\n\
         Inner(Named { n: 5 })\nRaw(\"still here\")\nRaw(\"still here\")\n"
    );
}

/// The payload whose type is genuinely not `Clone` still refuses, and refuses at the
/// program's own call rather than inside the derive: the impl is written, and its
/// body asks the payload for a `Clone` the payload does not have.
#[test]
fn a_variant_payload_that_is_not_clone_still_refuses() {
    const SOURCE: &str = r#"
struct NoClone {
    n: u32,
}

#[derive(Clone)]
enum Holder {
    Absent,
    Shape(NoClone),
}

fn main() {
    let h = Holder::Shape(NoClone { n: 1 });
    let _ = h.clone();
    println!("cloned");
}
"#;
    let (status, _, _, stderr) = compile(SOURCE, "not-clone");
    assert_eq!(status, Some(1), "a payload with no `Clone` is an error, not a warning: {stderr}");
    assert!(!stderr.contains("panicked at"), "the compiler panicked:\n{stderr}");
    assert!(
        stderr.contains("NoClone") && stderr.contains("clone"),
        "the refusal names the payload and the call:\n{stderr}"
    );
}
