//! Unqualified method calls on a trait object have to follow rustc's trait scope
//! rules: one in-scope trait with `fmt` on a boxed object selects that trait, two
//! candidates are rustc's E0034, and a borrowed object with both supertrait slots
//! is ambiguous.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-dyn-fmt-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

fn build(source: &str, name: &str) -> (bool, String, PathBuf) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("probe");
    let built = Command::new(bustc())
        .args(["--edition=2024", "--crate-type", "bin", "--emit=link", "-o"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    (built.status.success(), String::from_utf8_lossy(&built.stderr).into_owned(), out)
}

#[test]
fn an_in_scope_display_impl_selects_display_on_a_boxed_error() {
    let source = r#"
use std::error::Error;
use std::fmt;

struct Leaf;
impl fmt::Debug for Leaf { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("leaf-debug") } }
impl fmt::Display for Leaf { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("leaf-display") } }
impl Error for Leaf {}

struct Wrapped(Box<dyn Error + Send + Sync>);
impl fmt::Display for Wrapped {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.0.fmt(f) }
}

fn main() { let w = Wrapped(Box::new(Leaf)); println!("{}", w); }
"#;
    let (ok, stderr, out) = build(source, "boxed-display");
    assert!(ok, "display forwarding must resolve to Display:\n{stderr}");
    let ran = Command::new(out).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "leaf-display\n");
}

#[test]
fn a_debug_impl_selects_debug_on_a_boxed_error() {
    let source = r#"
use std::error::Error;
use std::fmt;

struct Leaf;
impl fmt::Debug for Leaf { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("leaf-debug") } }
impl fmt::Display for Leaf { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("leaf-display") } }
impl Error for Leaf {}

struct Wrapped(Box<dyn Error + Send + Sync>);
impl fmt::Debug for Wrapped {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { self.0.fmt(f) }
}

fn main() { let w = Wrapped(Box::new(Leaf)); println!("{:?}", w); }
"#;
    let (ok, stderr, out) = build(source, "boxed-debug");
    assert!(ok, "debug forwarding must resolve to Debug:\n{stderr}");
    let ran = Command::new(out).output().expect("the program runs");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "leaf-debug\n");
}

#[test]
fn two_fmt_candidates_on_a_borrowed_error_are_e0034() {
    let source = r#"
use std::error::Error;
use std::fmt;

fn show(e: &dyn Error, f: &mut fmt::Formatter) -> fmt::Result { e.fmt(f) }
fn main() {}
"#;
    let (ok, stderr, _) = build(source, "borrowed-ambiguous");
    assert!(!ok, "a borrowed trait object with two fmt slots must be refused");
    assert!(stderr.contains("E0034"), "rustc's ambiguity code is expected:\n{stderr}");
}
