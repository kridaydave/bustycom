//! A `Cow<str>` compares with the text it answers, and a `Cow` of anything else
//! is refused by the construct it is.
//!
//! `String::from_utf8_lossy(b"hello") == "hello"` refused on both sides —
//! `a comparison between `Cow<str>` and `&str` (one of them is not text)` — and
//! with a `String`, a second `Cow` and a temporary, because the text-pair table
//! had no `Cow` row and the view a text comparison reads had no arm for one.
//! rustc accepts every one of them: `PartialEq<str> for Cow`, `PartialEq<&str>
//! for Cow`, `PartialEq<String> for Cow` and the derived `impl PartialEq for
//! Cow`, with the three reverse impls. The corpus sees the behaviour
//! (`conformance/corpus/str/cow_compares_with_text.rs`); this test reads the
//! answers, including the rows that must be `0`, so a body that always says yes
//! fails here.
//!
//! The refusals this does not widen are named beside it, because a refusal that
//! says `Cow` has no `PartialEq` impl at all is a claim about the library and not
//! true: a `Cow<[u8]>` is refused as the comparison this build does not do, an
//! ordering as an ordering, and the `std::ffi`/`std::path` pairs with rustc's own
//! `E0277` sentence, since rustc has no impl for those either.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-cow-compare-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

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

/// `Cow<str> == &str` both ways, `!=`, the owned half, `String` on either side, a
/// second `Cow`, a temporary, and rows that must answer 0.
const COMPARES: &str = r#"
use std::borrow::Cow;

fn main() {
    let borrowed: Cow<str> = Cow::Borrowed("hello");
    let owned: Cow<str> = String::from_utf8_lossy(&[0x41, 0xFF]);
    let text = String::from("hello");
    println!("{} {}", borrowed == "hello", "hello" == borrowed);
    println!("{} {}", borrowed != "hell", "hell" != borrowed);
    println!("{}", borrowed == "hell");
    println!("{} {}", owned == "A\u{FFFD}", "A\u{FFFD}" == owned);
    println!("{}", owned == borrowed);
    println!("{} {}", borrowed == text, text == borrowed);
    println!("{} {}", borrowed == borrowed.clone(), owned != borrowed);
    println!("{} {}", String::from_utf8_lossy(b"hi") == "hi", String::from_utf8_lossy(b"hel") == "hello");
}
"#;

#[test]
fn a_cow_compares_with_the_text_it_answers() {
    let dir = scratch("compares");
    let built = build(&dir, "compares.rs", COMPARES);
    assert!(
        built.status.success(),
        "the comparison is accepted: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("compares.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "true true\ntrue true\nfalse\ntrue true\nfalse\ntrue true\ntrue true\ntrue false\n",
        "every row is rustc's answer: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

fn refused(name: &str, source: &str) -> String {
    let dir = scratch(name);
    let built = build(&dir, &format!("{name}.rs"), source);
    let stderr = String::from_utf8_lossy(&built.stderr).into_owned();
    assert!(!built.status.success(), "the shape is refused: {stderr}");
    stderr
}

#[test]
fn a_cow_of_bytes_is_refused_as_that_comparison() {
    let stderr = refused(
        "bytes",
        r#"
use std::borrow::Cow;

fn main() {
    let a: Cow<[u8]> = Cow::Borrowed(b"hi");
    let b = a.clone();
    println!("{}", a == b);
}
"#,
    );
    assert!(stderr.contains("error[BUSTY002]"), "the refusal carries its code: {stderr}");
    assert!(
        stderr.contains("this build compares a `Cow` whose own text is `str`"),
        "the refusal names the comparison and not a missing library impl: {stderr}"
    );
    assert!(!stderr.contains("it has no `PartialEq` impl"), "no claim about the library: {stderr}");
}

#[test]
fn a_cow_ordered_against_text_is_refused_as_an_ordering() {
    let stderr = refused(
        "ordering",
        r#"
fn main() {
    let c = std::borrow::Cow::Borrowed("hello");
    println!("{}", c < "x");
}
"#,
    );
    assert!(stderr.contains("error[BUSTY002]"), "the ordering is a named refusal: {stderr}");
    assert!(
        stderr.contains("an ordering comparison between `Cow<str>` and `&str`"),
        "the refusal names both sides and the ordering: {stderr}"
    );
}

#[test]
fn a_cow_against_a_path_or_ffi_text_is_rustc_s_e0277() {
    let stderr = refused(
        "osstr",
        r#"
use std::ffi::OsStr;

fn main() {
    let c = std::borrow::Cow::Borrowed("hello");
    let o = OsStr::new("hello");
    println!("{}", c == o);
}
"#,
    );
    assert!(stderr.contains("error[E0277]"), "rustc has no impl either, so the code is its own: {stderr}");
    assert!(
        stderr.contains("the standard library has no `PartialEq` impl for that pair"),
        "the sentence is rustc's: {stderr}"
    );
}
