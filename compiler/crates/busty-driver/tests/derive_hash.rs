//! `#[derive(Hash)]` against its own promise: equal values hash equal, each field
//! is felt, and field order is what the hash mixes.
//!
//! This is the one derive whose *number* cannot be compared with rustc's: the sink
//! is `std::collections::hash_map::DefaultHasher`, which is 64-bit FNV-1a here and
//! SipHash-1-3 with a per-process seed there, so no two runs of either compiler
//! agree on a hash value. The divergence is named in `compiler/corpus/README.md`;
//! what is checked here is the property the derive exists for, which the hasher's
//! identity cannot change:
//!
//! - two values that `Eq` calls equal hash equal, including through a nested
//!   derived type;
//! - a different field value changes the hash;
//! - two fields of one type whose values are swapped hash differently, which is
//!   what "mixed in declaration order" means when the fields are interchangeable;
//! - a `String`'s bytes and its length are both mixed, so two strings that differ
//!   only in length do not collide by construction;
//! - an enum's tag is part of the hash, so a unit variant and a payload variant
//!   holding the value a tag would otherwise be do not collide.
//!
//! A hash that dropped a field fails one of these; an impl that mixed the fields
//! which-way-round fails the swap.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-derive-hash-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile one program, run it, answer (exit status, stdout, stderr).
fn run(source: &str, name: &str) -> (Option<i32>, String, String) {
    let dir = scratch(name);
    let file = dir.join("main.rs");
    std::fs::write(&file, source).expect("the program");
    let out = dir.join("out");
    std::fs::create_dir_all(&out).expect("an output directory");
    let compiled = Command::new(bustc())
        .args(["--crate-name", "probe", "--edition=2024", "--crate-type", "bin", "--emit=link"])
        .args(["--error-format=json", "--out-dir"])
        .arg(&out)
        .arg(&file)
        .output()
        .expect("bustc runs");
    if compiled.status.code() != Some(0) {
        return (compiled.status.code(), String::new(), String::from_utf8_lossy(&compiled.stderr).into_owned());
    }
    let ran = Command::new(out.join("probe")).output().expect("the program runs");
    (
        ran.status.code(),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
        String::from_utf8_lossy(&ran.stderr).into_owned(),
    )
}

const PROBE: &str = r#"
use std::hash::{Hash, Hasher};

#[derive(Clone, PartialEq, Eq, Hash)]
struct Inner {
    digits: u64,
    suffix: u64,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Outer {
    inner: Inner,
    name: &str,
    flag: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Kind {
    Empty,
    Count(u64),
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Bucket {
    items: Vec<Inner>,
    counts: Vec<u64>,
    best: Option<u64>,
    tags: [Inner; 2],
}

fn hash_outer(value: &Outer) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn hash_inner(value: &Inner) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn hash_kind(value: &Kind) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn hash_bucket(value: &Bucket) -> u64 {
    let mut state = std::collections::hash_map::DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn main() {
    let a = Outer { inner: Inner { digits: 1, suffix: 2 }, name: "ab", flag: true };
    let b = Outer { inner: Inner { digits: 1, suffix: 2 }, name: "ab", flag: true };
    let inner_changed = Outer { inner: Inner { digits: 1, suffix: 3 }, name: "ab", flag: true };
    let name_changed = Outer { inner: Inner { digits: 1, suffix: 2 }, name: "ac", flag: true };
    let longer_name = Outer { inner: Inner { digits: 1, suffix: 2 }, name: "ab\0", flag: true };
    let flag_changed = Outer { inner: Inner { digits: 1, suffix: 2 }, name: "ab", flag: false };

    println!("{}", a == b);
    println!("{}", hash_outer(&a) == hash_outer(&b));
    println!("{}", hash_outer(&a) == hash_outer(&inner_changed));
    println!("{}", hash_outer(&a) == hash_outer(&name_changed));
    println!("{}", hash_outer(&a) == hash_outer(&longer_name));
    println!("{}", hash_outer(&a) == hash_outer(&flag_changed));

    let forward = Inner { digits: 1, suffix: 2 };
    let backward = Inner { digits: 2, suffix: 1 };
    println!("{}", forward == backward);
    println!("{}", hash_inner(&forward) == hash_inner(&backward));

    let zero = Kind::Count(0);
    let empty = Kind::Empty;
    println!("{}", zero == empty);
    println!("{}", hash_kind(&zero) == hash_kind(&empty));
    let four = Kind::Count(4);
    let also_four = Kind::Count(4);
    println!("{}", hash_kind(&four) == hash_kind(&also_four));

    let mut base = Bucket {
        items: Vec::new(),
        counts: Vec::new(),
        best: None,
        tags: [Inner { digits: 1, suffix: 2 }, Inner { digits: 3, suffix: 4 }],
    };
    base.items.push(Inner { digits: 1, suffix: 2 });
    base.counts.push(1);
    let twin = base.clone();
    println!("{}", base == twin);
    println!("{}", hash_bucket(&base) == hash_bucket(&twin));
    let mut deep = base.clone();
    deep.items.pop();
    deep.items.push(Inner { digits: 9, suffix: 9 });
    println!("{}", hash_bucket(&base) == hash_bucket(&deep));
    let mut longer = base.clone();
    longer.counts.push(7);
    println!("{}", hash_bucket(&base) == hash_bucket(&longer));
    let mut tagged = base.clone();
    tagged.best = Some(0);
    println!("{}", hash_bucket(&base) == hash_bucket(&tagged));
    let mut array = base.clone();
    array.tags[1] = Inner { digits: 3, suffix: 5 };
    println!("{}", hash_bucket(&base) == hash_bucket(&array));
}
"#;

#[test]
fn a_derived_hash_agrees_with_eq_and_mixes_fields_in_declaration_order() {
    let (status, stdout, stderr) = run(PROBE, "agrees");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    assert_eq!(
        stdout,
        "true\ntrue\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue\ntrue\nfalse\nfalse\nfalse\nfalse\n",
        "equal values hash equal, every field is felt, the swap is felt and the tag is part of the hash"
    );
}

/// A `BTreeMap` field, which is serde_json's `Value` holding `Map<String, Value>`:
/// the derive hands the table to its own `Hash` — rustc's `impl Hash for
/// BTreeMap`, the length and then each entry in key order — and the field after it
/// must still reach the sink. The insertion order is not the table's order, so two
/// documents built out of the same entries hash equal however they were built.
const SORTED_TABLE: &str = r#"
use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Hash)]
struct Doc {
    fields: BTreeMap<String, u64>,
    tags: Vec<String>,
}

fn table(entries: &[(&str, u64)]) -> BTreeMap<String, u64> {
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    let mut at: usize = 0;
    while at < entries.len() {
        map.insert(String::from(entries[at].0), entries[at].1);
        at = at + 1;
    }
    map
}

fn doc_hash(doc: &Doc) -> u64 {
    let mut state = DefaultHasher::new();
    doc.hash(&mut state);
    state.finish()
}

fn table_hash(map: &BTreeMap<String, u64>) -> u64 {
    let mut state = DefaultHasher::new();
    map.hash(&mut state);
    state.finish()
}

fn main() {
    let doc = Doc { fields: table(&[("alpha", 1), ("beta", 2)]), tags: vec![String::from("one")] };
    let other = Doc { fields: table(&[("beta", 2), ("alpha", 1)]), tags: vec![String::from("one")] };
    let grown = Doc { fields: table(&[("alpha", 1), ("beta", 2), ("gamma", 3)]), tags: vec![String::from("one")] };
    let retagged = Doc { fields: table(&[("alpha", 1), ("beta", 2)]), tags: vec![String::from("two")] };
    println!("{}", doc_hash(&doc) == doc_hash(&other));
    println!("{}", doc_hash(&doc) == doc_hash(&grown));
    println!("{}", doc_hash(&doc) == doc_hash(&retagged));
    println!("{}", table_hash(&table(&[("alpha", 1), ("beta", 2)])) == table_hash(&table(&[("beta", 2), ("alpha", 1)])));
    println!("{}", table_hash(&table(&[("alpha", 1)])) == table_hash(&table(&[("alpha", 2)])));
}
"#;

#[test]
fn a_sorted_table_field_hashes_in_key_order_and_the_field_after_it_is_felt() {
    let (status, stdout, stderr) = run(SORTED_TABLE, "sorted-table");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    assert_eq!(
        stdout,
        "true\nfalse\nfalse\ntrue\nfalse\n",
        "a table's hash is its key order and not its insertion order, and the field after it is still mixed"
    );
}
