//! `{:?}` over a function pointer: the address rustc's `Pointer` impl writes.
//!
//! A function pointer's `Debug` is not a shape a case can compare. rustc 1.100.1
//! prints `0x55b609233cb0` for `println!("{:?}", f)` on `fn(u8) -> u8` — the
//! function's address under whatever layout the process got — so a conformance
//! case written against it would fail on the next run of the same binary. The
//! mechanism is proven here instead, in three parts:
//!
//! - the **shape**: the token is `0x` and lowercase hex, nothing else, and not
//!   the null address. That is the shape rustc's output has;
//! - the **value**: two writes of one function print the *same* token, and a
//!   second function prints a *different* one. A leaf that printed a constant, a
//!   stack address or the formatter's own address would pass the shape check and
//!   fail this one;
//! - the **containers**: `Some(…)`, a tuple's `(…, …)`, a `Vec`'s `[…]` and a
//!   `#[derive(Debug)]` field of `Option<fn(..)>` — clap_builder's
//!   `deferred: Option<fn(Self) -> Self>` — write the same token between rustc's
//!   brackets, which is the text rustc prints with the address substituted.
//!
//! The two controls are the types rustc *refuses*, and they must keep refusing:
//! `{}` on a function pointer (`E0277`: `Display` is not implemented for one) and
//! `{:?}` on a function **item**, which rustc names `fn(u8) -> u8 {one}` and
//! refuses as a type of its own. Admitting the item would accept a program rustc
//! rejects.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// Compile one program out of tree and run it, answering the compile's exit
/// status, the compiler's stderr, and the program's stdout when it ran.
fn compile(source: &str, name: &str) -> (Option<i32>, String, String) {
    let dir = std::env::temp_dir().join(format!("bustc-debug-fnptr-{}-{name}", std::process::id()));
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
        return (compiled.status.code(), stderr, String::new());
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    let stdout = String::from_utf8_lossy(&ran.stdout).into_owned();
    (ran.status.code(), stderr, stdout)
}

/// One line of the program's output as the address token it must be: `0x` and
/// one or more lowercase hex digits, and not the null address. This is the whole
/// of what a `Debug` of a function pointer is allowed to differ from a second run
/// in, so it is spelled once.
fn address(line: &str) -> String {
    let digits = line.strip_prefix("0x").unwrap_or_else(|| panic!("{line:?} is not an address: no `0x`"));
    assert!(!digits.is_empty(), "{line:?} is not an address: no digits");
    assert!(
        digits.chars().all(|digit| digit.is_ascii_digit() || ('a'..='f').contains(&digit)),
        "{line:?} is not an address: rustc writes lowercase hex"
    );
    assert_ne!(line, "0x0", "{line:?} is the null address, which no function has");
    line.to_owned()
}

const SHAPES: &str = r#"
fn one(x: u8) -> u8 { x + 1 }
fn two(x: u8) -> u8 { x + 2 }

#[derive(Debug)]
struct Wrap {
    f: Option<fn(u8) -> u8>,
    n: u8,
}

fn main() {
    let f: fn(u8) -> u8 = one;
    let g: fn(u8) -> u8 = two;
    println!("{:?}", f);
    println!("{:?}", f);
    println!("{:?}", g);
    println!("{:?}", Some(f));
    let none: Option<fn(u8) -> u8> = None;
    println!("{:?}", none);
    println!("{:?}", Wrap { f: Some(f), n: 3 });
    println!("{:?}", Wrap { f: None, n: 4 });
    println!("{:?}", (f, g));
    let v: Vec<fn(u8) -> u8> = vec![f, g];
    println!("{:?}", v);
}
"#;

#[test]
fn a_function_pointer_prints_its_own_address() {
    let (status, stderr, stdout) = compile(SHAPES, "shapes");
    assert_eq!(status, Some(0), "the program compiles and runs: {stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 9, "nine lines, one per write: {stdout:?}");

    let bare = address(lines[0]);
    assert_eq!(lines[1], bare, "one function has one address, written twice");
    let other = address(lines[2]);
    assert_ne!(other, bare, "two functions have two addresses");

    assert_eq!(lines[3], format!("Some({bare})"), "an `Option` payload is the same address");
    assert_eq!(lines[4], "None", "a `None` payload writes no address");
    assert_eq!(lines[5], format!("Wrap {{ f: Some({bare}), n: 3 }}"), "a derived field is rustc's text");
    assert_eq!(lines[6], "Wrap { f: None, n: 4 }", "a derived field of `None` is rustc's text exactly");
    assert_eq!(lines[7], format!("({bare}, {other})"), "a tuple element is the same address");
    assert_eq!(lines[8], format!("[{bare}, {other}]"), "a vector element is the same address");
}

const REFUSED_DISPLAY: &str = r#"
fn one(x: u8) -> u8 { x + 1 }

fn main() {
    let f: fn(u8) -> u8 = one;
    println!("{}", f);
}
"#;

const REFUSED_ITEM: &str = r#"
fn one(x: u8) -> u8 { x + 1 }

fn main() {
    println!("{:?}", one);
}
"#;

#[test]
fn the_two_types_rustc_refuses_keep_refusing() {
    let (status, stderr, _) = compile(REFUSED_DISPLAY, "display");
    assert_ne!(status, Some(0), "`{{}}` on a function pointer is rustc's `E0277`, not a formatted address");
    assert!(stderr.contains("Display"), "the refusal is the trait's: {stderr}");

    let (status, stderr, _) = compile(REFUSED_ITEM, "item");
    assert_ne!(status, Some(0), "`{{:?}}` on a function item is rustc's `E0277`: an item is its own type");
    assert!(stderr.contains("Debug"), "the refusal is the trait's: {stderr}");
}
