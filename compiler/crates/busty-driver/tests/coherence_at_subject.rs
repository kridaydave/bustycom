//! Two impls of one trait whose trait *arguments* are one type only where their
//! self types leave them open.
//!
//! `impl<T> Borrow<T> for Wrap<T>` beside `impl Borrow<i64> for Wrap<u8>` is a pair
//! rustc accepts: the self types say `T = u8`, and there the first impl's argument
//! is `u8` while the second's is `i64`. The arguments were compared on their own —
//! `T` meets `i64` because a parameter meets whatever its bounds admit — so the
//! pair read as a conflict and a program rustc compiles was refused `E0119`.
//!
//! The two directions are pinned on the whole stderr, because the accept case is a
//! program that must run: a narrowing that accepts everything would pass the first
//! test alone.
//!
//!   * an argument the settled subject contradicts is not a conflict — no `E0119`;
//!   * the same argument, where the subject settles it to that very type, is one
//!     impl of one type — `E0119` present;
//!   * a parameter the subject leaves open is still met by every argument, so two
//!     blanket impls of one trait are still `E0119` (rustc agrees).

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The whole stderr for one crate compiled as a binary, checkout-free.
fn compile(name: &str, source: &str) -> String {
    let dir = std::env::temp_dir().join(format!("bustc-coherence-at-subject-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let built = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&built.stderr).into_owned()
}

/// `T = u8` from the self types leaves the arguments `u8` and `i64`, which are two
/// types, so there is nothing for the blanket impl to conflict with.
#[test]
fn an_argument_the_subject_settles_away_from_is_not_a_conflict() {
    let stderr = compile(
        "distinct",
        r#"
use std::borrow::Borrow;

struct Wrap<T>(T);

impl<T> Borrow<T> for Wrap<T> {
    fn borrow(&self) -> &T {
        &self.0
    }
}

static BASE: i64 = 9;

impl Borrow<i64> for Wrap<u8> {
    fn borrow(&self) -> &i64 {
        &BASE
    }
}

fn main() {
    let w = Wrap(7u8);
    let v: &u8 = w.borrow();
    println!("{} {}", v, BASE);
}
"#,
    );
    assert!(
        !stderr.contains("E0119"),
        "an argument the self types settled away from was reported as a conflict:\n{stderr}"
    );
}

/// Where the self types settle the parameter *to* the written argument the two
/// impls are one impl of one type, and rustc's `E0119` stands: without this
/// direction the rule above would accept a crate rustc rejects.
#[test]
fn an_argument_the_subject_settles_to_is_still_a_conflict() {
    let stderr = compile(
        "same",
        r#"
use std::borrow::Borrow;

struct Wrap<T>(T);

impl<T> Borrow<T> for Wrap<T> {
    fn borrow(&self) -> &T {
        &self.0
    }
}

impl Borrow<u8> for Wrap<u8> {
    fn borrow(&self) -> &u8 {
        &self.0
    }
}

fn main() {}
"#,
    );
    assert!(
        stderr.contains("E0119"),
        "one type implemented one argument twice and coherence said nothing:\n{stderr}"
    );
}

/// Two blanket impls of one trait name one type at every instantiation, so they
/// conflict — the parameter the second writes is not a type its argument can be
/// settled away from.
#[test]
fn two_blanket_impls_are_still_a_conflict() {
    let stderr = compile(
        "blanket",
        r#"
struct Wrap<T>(T);

trait Tag<A> {}

impl<T> Tag<T> for Wrap<T> {}
impl<A> Tag<A> for Wrap<A> {}

fn main() {}
"#,
    );
    assert!(
        stderr.contains("E0119"),
        "two blanket impls of one trait were accepted:\n{stderr}"
    );
}
