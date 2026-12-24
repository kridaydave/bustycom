//! `RangeBounds::contains` and `Bound::<&T>::cloned` — the two prelude rows
//! `clap_builder`'s `RangedI64ValueParser` needs (`value_parser.rs:1333` and
//! `:1339`), and the two directions that must **not** become permissive with them.
//!
//! The corpus pins the answers (`p119_bound_pair_contains_*`,
//! `p119_bound_cloned_*`) and both refusals (`refusals/bound_*`). These assert the
//! same four facts beside it, so a later landing that widens the pair into
//! accepting every item is caught by a test rather than by a crate.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

/// The scratch directory one case owns: named for the test and the process, so two
/// cases in one process cannot delete each other's build.
fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bustc-range-bounds-{}-{name}", std::process::id()))
}

fn build(source: &str, name: &str) -> std::process::Output {
    let dir = scratch(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .arg("--out-dir")
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs")
}

fn refuse(source: &str, name: &str) -> String {
    let built = build(source, name);
    let _ = std::fs::remove_dir_all(scratch(name));
    assert!(!built.status.success(), "{name}: a program rustc rejects compiled");
    String::from_utf8_lossy(&built.stderr).into_owned()
}

fn accept(source: &str, name: &str) -> String {
    let built = build(source, name);
    assert!(
        built.status.success(),
        "{name}: a program rustc accepts was refused: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(scratch(name).join("out").join("probe")).output().expect("the program runs");
    let _ = std::fs::remove_dir_all(scratch(name));
    String::from_utf8_lossy(&ran.stdout).into_owned()
}

/// The pair answers the item at both ends: `Included(1)..Excluded(5)` holds `3` and
/// `1`, and refuses `5` and `0` — so an answer of `true` for every item cannot pass.
#[test]
fn a_pair_of_bounds_answers_a_contains_over_its_two_ends() {
    let source = "use std::ops::{Bound, RangeBounds};\n\
                  fn main() {\n\
                  let pair = (Bound::Included(1i64), Bound::Excluded(5i64));\n\
                  let three = 3i64;\n\
                  println!(\"{} {} {} {}\", pair.contains(&three), pair.contains(&1i64), pair.contains(&5i64), pair.contains(&0i64));\n\
                  }\n";
    assert_eq!(accept(source, "pair-contains").trim(), "true true false false");
}

/// `Bound::<&T>::cloned` copies a `Clone` payload out and leaves the source alone:
/// the original is mutated after the clone, and the copy keeps the old text.
#[test]
fn cloned_copies_a_payload_that_is_clone_and_not_copy() {
    let source = "use std::ops::Bound;\n\
                  #[derive(Clone)] struct Tag(String);\n\
                  fn main() {\n\
                  let mut original = Tag(String::from(\"before\"));\n\
                  let owned = Bound::Included(&original).cloned();\n\
                  original.0.push_str(\"-mutated\");\n\
                  match owned {\n\
                  Bound::Included(tag) => println!(\"owned {} original {}\", tag.0, original.0),\n\
                  _ => println!(\"unbounded\"),\n\
                  }\n\
                  }\n";
    assert_eq!(accept(source, "cloned-owning").trim(), "owned before original before-mutated");
}

/// The guard on `cloned`: `Bound<&T>::cloned` is bounded by `Clone`, so a payload
/// that is neither `Copy` nor `Clone` is refused with rustc's own sentence naming
/// the obligation — not copied by bytes.
#[test]
fn cloned_refuses_a_payload_that_is_neither_copy_nor_clone() {
    let source = "use std::ops::Bound;\n\
                  struct NoClone(i64);\n\
                  fn main() {\n\
                  let x = NoClone(3);\n\
                  let bound = Bound::Included(&x);\n\
                  let _owned = bound.cloned();\n\
                  }\n";
    let stderr = refuse(source, "cloned-not-clone");
    assert!(stderr.contains("error[E0599]"), "{stderr}");
    assert!(stderr.contains("`NoClone: Clone` does not hold"), "{stderr}");
}

/// The guard on `contains`: an item of a type the pair does not hold is refused at
/// the argument, which is rustc's own `E0308` — the pair's `item: &T` is `&i64`,
/// and `&\"three\"` is not.
#[test]
fn contains_refuses_an_item_of_another_type() {
    let source = "use std::ops::{Bound, RangeBounds};\n\
                  fn main() {\n\
                  let pair = (Bound::Included(1i64), Bound::Excluded(5i64));\n\
                  println!(\"{}\", pair.contains(&\"three\"));\n\
                  }\n";
    let stderr = refuse(source, "contains-mismatch");
    assert!(stderr.contains("error[E0308]"), "{stderr}");
    assert!(stderr.contains("mismatched types"), "{stderr}");
    assert!(!stderr.contains("error[BUSTY001]"), "an internal error is not a refusal: {stderr}");
}
