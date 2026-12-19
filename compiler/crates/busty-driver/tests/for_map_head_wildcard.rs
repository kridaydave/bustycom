//! A `for` head is a pattern, and `_` in one is a side the head does not name.
//!
//! `for (k, _) in map.iter()` was refused with *a `for` loop over `&BTreeMap` … is not
//! implemented in this build*, while the same loop with `v` in the wildcard's place
//! compiled and iterated in key order. The sentence named the map and the map was never
//! the shape: `simple_for_head` asked `name(&elems[1])?`, a `_` answered nothing, the
//! head fell back to the binder `match` uses for an arbitrary pattern, and that binder
//! walks the iterable as one name — which the map walk does not do.
//!
//! Two things are pinned here, because narrowing a refusal is two claims. A wildcard
//! side is the entry's other half left unnamed, and the loop answers what rustc prints
//! for it — over a table, over a sequence of pairs, over `enumerate` and over
//! `char_indices`, which are the four walks that read a pair head. And a head that
//! binds a map's entry to *one* name is still refused, with a sentence that names the
//! head; a repair that only deleted the refusal would have made the second claim false.

use std::path::{Path, PathBuf};
use std::process::Command;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("busty-for-head-{}-{name}", std::process::id()));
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

/// A wildcard in each side of a map's pair head, over `map.iter()`, over `&map` and
/// over the map by value: rustc's key order, the named half printed and the unnamed
/// half dropped. The values are numbers — a map whose value owns a buffer is a refusal
/// of its own here, and a program that could not compile would say nothing about the
/// head.
const WILDCARD_MAP: &str = r#"
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<u32, u32> = BTreeMap::new();
    map.insert(3, 30);
    map.insert(1, 10);
    map.insert(2, 20);
    for (k, _) in map.iter() {
        println!("{}", k);
    }
    for (_, v) in map.iter() {
        println!("{}", v);
    }
    for (_, _) in map.iter() {}
    for (k, _) in &map {
        println!("borrowed {}", k);
    }
    for (k, _) in map {
        println!("moved {}", k);
    }
}
"#;

/// `for (k, _) in map.iter()` answers what rustc prints, and the map is not refused.
#[test]
fn a_wildcard_side_of_a_map_entry_head_walks_the_map() {
    let dir = scratch("map");
    let built = build(&dir, "main.rs", WILDCARD_MAP);
    assert!(
        built.status.success(),
        "the compiler refused a wildcard pair head: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("main.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "1\n2\n3\n10\n20\n30\nborrowed 1\nborrowed 2\nborrowed 3\nmoved 1\nmoved 2\nmoved 3\n",
        "key order, the named half printed, and the unnamed half dropped: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

/// The three other pair walks read the same `_`: a sequence of pairs, `enumerate` and
/// `char_indices`.
#[test]
fn a_wildcard_side_of_a_sequence_pair_head_reads_the_named_half() {
    let dir = scratch("sequence");
    let built = build(
        &dir,
        "pairs.rs",
        r#"
fn main() {
    let pairs = vec![(1, 'a'), (2, 'b')];
    for (n, _) in &pairs {
        println!("{}", n);
    }
    for (_, c) in &pairs {
        println!("{}", c);
    }
    for (i, _) in pairs.iter().enumerate() {
        println!("{}", i);
    }
    for (_, pair) in pairs.iter().enumerate() {
        println!("{}", pair.0);
    }
    for (i, _) in "héllo".char_indices() {
        println!("{}", i);
    }
    for (_, c) in "ab".char_indices() {
        println!("{}", c);
    }
    for (_, _) in "ab".char_indices() {}
}
"#,
    );
    assert!(
        built.status.success(),
        "the compiler refused a wildcard pair head: {}",
        String::from_utf8_lossy(&built.stderr)
    );
    let ran = Command::new(dir.join("pairs.rs.out")).output().expect("the program runs");
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "1\n2\na\nb\n0\n1\n1\n2\n0\n1\n3\n4\n5\na\nb\n",
        "every named half, in the order the walk visits it: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    assert_eq!(ran.status.code(), Some(0), "the program exited cleanly");
}

/// A map's entry bound to one name is the shape that is genuinely not lowered, and the
/// sentence has to say so: the entry is a pair, so the head is what the walk cannot
/// answer — not the map, which iterates.
#[test]
fn a_map_entry_bound_to_one_name_is_refused_by_its_head() {
    let dir = scratch("one-name");
    let built = build(
        &dir,
        "one.rs",
        r#"
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<u32, u32> = BTreeMap::new();
    map.insert(1, 10);
    for entry in map.iter() {
        println!("{}", entry.0 + entry.1);
    }
}
"#,
    );
    let stderr = String::from_utf8_lossy(&built.stderr);
    assert!(!built.status.success(), "one name over a map entry is still refused: {stderr}");
    assert!(stderr.contains("error[BUSTY002]"), "refused as a surface this build owes: {stderr}");
    assert!(
        stderr.contains("whose head binds one name over"),
        "the sentence names the head that cannot be answered: {stderr}"
    );
    assert!(
        !stderr.contains("a `for` loop over"),
        "and not the map, which iterates: {stderr}"
    );
}
