//! A `Cow<str>` compares with the text it answers and a `Cow<[u8]>` with the
//! bytes it views, and the pairs rustc has no impl for are refused by name.
//!
//! `String::from_utf8_lossy(b"hello") == "hello"` once refused on both sides —
//! `a comparison between `Cow<str>` and `&str` (one of them is not text)` — and
//! with a `String`, a second `Cow` and a temporary, because the text-pair table
//! had no `Cow` row and the view a text comparison reads had no arm for one.
//! rustc accepts every one of them: `PartialEq<str> for Cow`, `PartialEq<&str>
//! for Cow`, `PartialEq<String> for Cow` and the derived `impl PartialEq for
//! Cow`, with the three reverse impls. The corpus sees the behaviour
//! (`conformance/corpus/str/cow_compares_with_text.rs`,
//! `conformance/corpus/crate/cow_bytes_compares.rs`); this test reads the
//! answers, including the rows that must be `0`, so a body that always says yes
//! fails here.
//!
//! The refusals this does not widen are named beside it, because a refusal that
//! says `Cow` has no `PartialEq` impl at all is a claim about the library and not
//! true: an ordering is refused as an ordering and the `std::ffi`/`std::path`
//! pairs with rustc's own `E0277` sentence, since rustc has no impl for those
//! either. The same holds the other way for the byte form: `Cow<[u8]>` with a
//! `&str`, with `Cow<str>` or with a scalar is `E0277` in rustc too, while a
//! `Vec<u8>` and a `&[u8; N]` value are impls rustc has that this build still
//! refuses as its own gap and never as a missing library impl. A `Cow` built from
//! a byte *array* was in that list and is answered now.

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

/// `Cow<[u8]> == Cow<[u8]>` both ways round an equality and an inequality, and
/// `Cow<[u8]> == &[u8]`, over equal, unequal, prefix, empty and offset runs.
const BYTES: &str = r#"
use std::borrow::Cow;

fn truth(name: &str, value: bool) {
    println!("{} {}", name, value as i32);
}

fn main() {
    let hi: Cow<[u8]> = Cow::Borrowed(b"hi");
    let same: Cow<[u8]> = Cow::Borrowed(b"hi");
    let other: Cow<[u8]> = Cow::Borrowed(b"ho");
    let prefix: Cow<[u8]> = Cow::Borrowed(b"h");
    let empty: Cow<[u8]> = Cow::Borrowed(b"");
    let text: &[u8] = b"hi";
    let hello = b"hello";
    let part: Cow<[u8]> = Cow::Borrowed(&hello[1..3]);
    let el: Cow<[u8]> = Cow::Borrowed(b"el");

    truth("cow_eq_cow", hi == same);
    truth("cow_eq_other", hi == other);
    truth("cow_ne_other", hi != other);
    truth("cow_eq_prefix", hi == prefix);
    truth("empty_eq_empty", empty == empty);
    truth("empty_eq_text", empty == text);
    truth("cow_eq_text", hi == text);
    truth("cow_ne_text", hi != prefix);
    truth("part_eq_cow", part == el);
    truth("clone_eq_cow", hi.clone() == same);
}
"#;

#[test]
fn a_cow_of_bytes_compares_with_its_bytes() {
    let dir = scratch("bytes");
    let built = build(&dir, "bytes.rs", BYTES);
    assert!(
        built.status.success(),
        "the comparison is accepted: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("bytes.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "cow_eq_cow 1\ncow_eq_other 0\ncow_ne_other 1\ncow_eq_prefix 0\nempty_eq_empty 1\nempty_eq_text 0\ncow_eq_text 1\ncow_ne_text 1\npart_eq_cow 1\nclone_eq_cow 1\n",
        "every row is rustc's answer: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

#[test]
fn a_cow_of_bytes_ordered_is_refused_as_an_ordering() {
    let stderr = refused(
        "bytes-ordering",
        r#"
use std::borrow::Cow;

fn main() {
    let a: Cow<[u8]> = Cow::Borrowed(b"ab");
    let b: Cow<[u8]> = Cow::Borrowed(b"ac");
    println!("{}", a < b);
}
"#,
    );
    assert!(stderr.contains("error[BUSTY002]"), "the refusal carries its code: {stderr}");
    assert!(
        stderr.contains("an ordering comparison between `Cow<[u8]>` and `Cow<[u8]>`"),
        "the refusal names the ordering and both sides: {stderr}"
    );
    assert!(!stderr.contains("`PartialEq` impl"), "no claim about the library: {stderr}");
}

#[test]
fn a_cow_of_bytes_against_text_is_rustc_s_e0277() {
    for (name, source) in [
        ("bytes-text", "let c: Cow<[u8]> = Cow::Borrowed(b\"hi\");\n    println!(\"{}\", c == \"hi\");"),
        ("text-reverse", "let c: Cow<[u8]> = Cow::Borrowed(b\"hi\");\n    let b: &[u8] = b\"hi\";\n    println!(\"{}\", b == c);"),
    ] {
        let stderr = refused(
            name,
            &format!("use std::borrow::Cow;\n\nfn main() {{\n    {source}\n}}\n"),
        );
        assert!(stderr.contains("error[E0277]"), "rustc has no impl either: {stderr}");
        assert!(
            stderr.contains("the standard library has no `PartialEq` impl for that pair"),
            "the sentence is rustc's: {stderr}"
        );
    }
}

/// `Cow<[u8]>` against a `Cow` built from a byte **array** — `Cow::Borrowed(b"h")`
/// — in both orders and with `!=`. This was this build's own gap and was pinned as
/// one (`a_cow_of_a_byte_array_is_this_build_s_gap_and_says_so`): a comparison with
/// one side a place and the other a value was read through the value path, and the
/// `Cow` of an array had no row there. It is answered now, by the rule that borrows
/// the place side of a comparison, so the rows are rustc's answers and not a
/// refusal.
#[test]
fn a_cow_of_a_byte_array_compares_with_the_slice_it_views() {
    let dir = scratch("bytes-array");
    let built = build(
        &dir,
        "bytes-array.rs",
        r#"
use std::borrow::Cow;

fn main() {
    let c: Cow<[u8]> = Cow::Borrowed(b"hi");
    println!("{} {}", c == Cow::Borrowed(b"h"), c == Cow::Borrowed(b"hi"));
    println!("{} {}", Cow::Borrowed(b"h") == c, c != Cow::Borrowed(b"ho"));
}
"#,
    );
    assert!(
        built.status.success(),
        "the comparison is accepted: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("bytes-array.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "false true\nfalse true\n",
        "every row is rustc's answer: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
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

/// `Cow::Owned` of a `Vec<u8>` into a `Cow<[u8]>`: the byte `Cow`'s owned half is
/// rustc's `<[u8] as ToOwned>::Owned`, a vector, where the floor's declaration
/// writes the one `String` it lays out for text. Every row the corpus case
/// (`conformance/corpus/crate/cow_bytes_owned.rs`) prints is read here too, so a
/// build that refuses the construction — `expected `String`, found `Vec<u8>`` —
/// fails this test at the build rather than at the behaviour.
const OWNED_BYTES: &str = r#"
use std::borrow::Cow;

fn truth(name: &str, value: bool) {
    println!("{} {}", name, value as i32);
}

fn main() {
    let want: &[u8] = &[1u8, 2u8];
    let owned: Cow<[u8]>;
    {
        let mut source: Vec<u8> = Vec::new();
        source.push(1u8);
        source.push(2u8);
        owned = Cow::Owned(source);
    }
    truth("outlives_its_source", owned == want);
    let copy = owned.clone();
    truth("clone_equal", copy == owned);
    let borrowed: Cow<[u8]> = Cow::Borrowed(want);
    truth("eq_borrowed", owned == borrowed);
    match owned {
        Cow::Borrowed(b) => println!("borrowed {}", b.len()),
        Cow::Owned(v) => println!("owned {}", v.len()),
    }
    let text: Cow<str> = Cow::Owned(String::from("yo"));
    println!("{}", text);
}
"#;

#[test]
fn a_cow_of_bytes_owns_a_vector() {
    let dir = scratch("owned-bytes");
    let built = build(&dir, "owned.rs", OWNED_BYTES);
    assert!(
        built.status.success(),
        "the owned construction is accepted: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("owned.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "outlives_its_source 1\nclone_equal 1\neq_borrowed 1\nowned 2\nyo\n",
        "every row is rustc's answer: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

/// The owned payload belongs to the `B` the `Cow` names: a `Vec<u8>` where a
/// `String` is wanted and a `String` where a `Vec<u8>` is wanted are both
/// `E0308`, and the sentence names the type the half the program wrote needs.
#[test]
fn a_cow_owned_payload_of_the_wrong_type_is_refused() {
    for (name, source, wanted, found) in [
        (
            "owned-text-from-bytes",
            "let c: Cow<str> = Cow::Owned(vec![1u8, 2u8]);\n    println!(\"{}\", c);",
            "`String`",
            "`Vec<u8>`",
        ),
        (
            "owned-bytes-from-text",
            "let c: Cow<[u8]> = Cow::Owned(String::from(\"x\"));\n    println!(\"{}\", c == &[1u8][..]);",
            "`Vec<u8>`",
            "`String`",
        ),
    ] {
        let stderr = refused(
            name,
            &format!("use std::borrow::Cow;\n\nfn main() {{\n    {source}\n}}\n"),
        );
        assert!(stderr.contains("error[E0308]"), "the payload does not fit: {stderr}");
        assert!(
            stderr.contains(&format!("expected {wanted}, found {found}")),
            "the refusal names the payload type `{wanted}`: {stderr}"
        );
    }
}
