//! A key of this crate's own type, in the three places a key is read: `sort`, the
//! ordered table and the hashed table.
//!
//! Each of the three used to refuse such a key by name, because each read the
//! order or the hash off the key's *shape* — a scalar width, or a string's bytes —
//! and a struct has neither. What they read instead is the type's own derived impl,
//! and the two ways they reach it are different on purpose:
//!
//! - `sort` and `BTreeMap`/`BTreeSet` call the comparator the derive writes
//!   ([`busty_store::KEY_CMP`]), so the order is the type's own `<` and `==` — the
//!   walk `Ord::cmp` makes — and never the order of the key's bytes, which for a
//!   little-endian `u16` field would sort 256 below 1;
//! - `HashMap`/`HashSet` take a key only when its bytes *are* its value: every
//!   field a scalar, laid out back to back, so the layout's size is the sum of the
//!   fields'. There byte equality is the derived `Eq`, and a key with padding is
//!   refused instead, because two equal values can hold different padding bytes.
//!
//! The refusals are asserted here as well as the acceptances: a hand-written `Ord`
//! writes no comparator, so it is still refused, by name and not by its bytes.

use std::path::PathBuf;
use std::process::Command;

fn bustc() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bustc"))
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bustc-derive-key-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    dir
}

/// Compile one program, answer (exit status, stdout, stderr).
fn build(source: &str, name: &str) -> (Option<i32>, String, String) {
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

const SORTED: &str = r#"
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Empty,
    Dot(i32, i32),
    Named { label: u8 },
}

fn main() {
    let mut shapes = vec![Shape::Dot(2, 1), Shape::Named { label: 4 }, Shape::Empty, Shape::Dot(1, 5)];
    shapes.sort();
    println!("{}", shapes.len());
    println!("{}", shapes[0].busty_key_cmp(&shapes[3]));
    let mut at: usize = 0;
    while at < shapes.len() {
        match &shapes[at] {
            Shape::Empty => println!("empty"),
            Shape::Dot(a, b) => println!("dot {a} {b}"),
            Shape::Named { label } => println!("named {label}"),
        }
        at = at + 1;
    }
}
"#;

#[test]
fn a_sort_over_a_derived_order_puts_the_variants_in_declaration_order() {
    let (status, stdout, stderr) = build(SORTED, "sort");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    assert_eq!(
        stdout,
        "4\n-1\nempty\ndot 1 5\ndot 2 1\nnamed 4\n",
        "the sort is the enum's own order — variant first, then the payload — and not the bytes'"
    );
}

const BTREE: &str = r#"
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Version {
    major: u8,
    minor: u16,
}

fn main() {
    let mut versions: BTreeMap<Version, &str> = BTreeMap::new();
    versions.insert(Version { major: 0, minor: 256 }, "two-fifty-six");
    versions.insert(Version { major: 0, minor: 1 }, "one");
    versions.insert(Version::default(), "zero");
    println!("{}", versions.len());
    for (key, name) in &versions {
        println!("{} {} {}", key.major, key.minor, name);
    }
    println!("{}", versions.contains_key(&Version { major: 0, minor: 256 }));
    match versions.get(&Version { major: 0, minor: 1 }) {
        Some(name) => println!("{name}"),
        None => println!("absent"),
    }
    println!("{:?}", versions.remove(&Version::default()));
    println!("{}", versions.len());
}
"#;

#[test]
fn a_btree_keyed_by_a_derived_order_sorts_by_the_field_and_not_by_its_bytes() {
    let (status, stdout, stderr) = build(BTREE, "btree");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    // `u16` 256 is `00 01` in memory and `u16` 1 is `01 00`: a byte order would
    // put 1 first and call the table sorted.
    assert_eq!(
        stdout,
        "3\n0 0 zero\n0 1 one\n0 256 two-fifty-six\ntrue\none\nSome(\"zero\")\n2\n",
        "the order is the field's own, the lookups find what was stored, and a removal answers the value"
    );
}

const BTREESET: &str = r#"
use std::collections::BTreeSet;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let mut seen: BTreeSet<Point> = BTreeSet::new();
    seen.insert(Point { x: 1, y: 2 });
    seen.insert(Point { x: 1, y: 1 });
    seen.insert(Point { x: 1, y: 2 });
    println!("{} {}", seen.len(), seen.contains(&Point { x: 1, y: 1 }));
    let mut at: usize = 0;
    for point in &seen {
        println!("{} {}", point.x, point.y);
        at = at + 1;
    }
    println!("{at}");
}
"#;

#[test]
fn a_set_of_a_derived_order_keeps_one_of_an_equal_key_and_iterates_sorted() {
    let (status, stdout, stderr) = build(BTREESET, "btreeset");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    assert_eq!(stdout, "2 true\n1 1\n1 2\n2\n", "the set deduplicates by the derived order and iterates it");
}

const HASHMAP: &str = r#"
use std::collections::HashMap;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    id: u32,
    region: char,
}

fn main() {
    let mut table: HashMap<Key, i64> = HashMap::new();
    table.insert(Key { id: 1, region: 'e' }, 10);
    table.insert(Key { id: 2, region: 'e' }, 20);
    table.insert(Key { id: 1, region: 'e' }, 11);
    println!("{}", table.len());
    let probe = Key { id: 1, region: 'e' };
    match table.get(&probe) {
        Some(value) => println!("{value}"),
        None => println!("absent"),
    }
    println!("{}", table.contains_key(&Key { id: 9, region: 'w' }));
    println!("{:?}", table.remove(&probe));
    println!("{}", table.len());
}
"#;

#[test]
fn a_hash_key_whose_bytes_are_its_value_finds_the_entry_it_stored() {
    let (status, stdout, stderr) = build(HASHMAP, "hashmap");
    assert_eq!(status, Some(0), "the probe compiles and runs; stderr: {stderr}");
    assert_eq!(stdout, "2\n11\nfalse\nSome(11)\n1\n", "one entry per key, an insert replaces, and a removal answers the value");
}

const PADDED: &str = r#"
use std::collections::HashMap;

#[derive(PartialEq, Eq, Hash)]
struct Wide {
    tag: u8,
    id: u64,
}

fn main() {
    let mut table: HashMap<Wide, u8> = HashMap::new();
    table.insert(Wide { tag: 1, id: 2 }, 3);
    println!("{}", table.len());
}
"#;

#[test]
fn a_hash_key_with_padding_is_refused_by_name() {
    let (status, _, stderr) = build(PADDED, "padded");
    assert_eq!(status, Some(1), "a key with padding is refused; stderr: {stderr}");
    assert!(
        stderr.contains("a `HashMap` keyed by `Wide`"),
        "the refusal names the map and the key: {stderr}"
    );
    assert!(stderr.contains("BUSTY002"), "the refusal carries its code: {stderr}");
}

const HANDWRITTEN: &str = r#"
use std::collections::BTreeMap;

#[derive(PartialEq, Eq, PartialOrd)]
struct Local {
    id: u8,
}

impl Ord for Local {
    fn cmp(&self, other: &Local) -> core::cmp::Ordering {
        if self.id < other.id { core::cmp::Ordering::Less } else { if self.id == other.id { core::cmp::Ordering::Equal } else { core::cmp::Ordering::Greater } }
    }
}

fn main() {
    let mut table: BTreeMap<Local, u8> = BTreeMap::new();
    table.insert(Local { id: 1 }, 2);
    println!("{}", table.len());
}
"#;

#[test]
fn a_handwritten_order_is_refused_by_name_rather_than_ordered_by_its_bytes() {
    let (status, _, stderr) = build(HANDWRITTEN, "handwritten");
    assert_eq!(status, Some(1), "a hand-written order has no comparator to call; stderr: {stderr}");
    assert!(
        stderr.contains("a `BTreeMap` keyed by `Local`"),
        "the refusal names the map and the key: {stderr}"
    );
    assert!(stderr.contains("BUSTY002"), "the refusal carries its code: {stderr}");
}

const NO_TRAITS: &str = r#"
use std::collections::HashMap;

struct Point {
    x: i64,
}

fn main() {
    let mut table: HashMap<Point, i64> = HashMap::new();
    table.insert(Point { x: 1 }, 2);
    println!("{}", table.len());
}
"#;

/// The one acceptance this file exists to keep honest: a key whose layout is
/// padding-free is not a key whose bytes *are* its value unless the derivation the
/// byte comparison stands in for is there. rustc refuses the first `insert` with
/// `E0599` — `Point: Eq` and `Point: Hash` are not satisfied — and this build
/// refuses the map by name, which is the divergence `compiler/corpus/refusals/
/// hashmap_struct_key.rs` pins.
#[test]
fn a_key_with_no_hash_or_eq_at_all_is_refused_rather_than_compared_by_its_bytes() {
    let (status, _, stderr) = build(NO_TRAITS, "no-traits");
    assert_eq!(status, Some(1), "a bare struct key is refused; stderr: {stderr}");
    assert!(stderr.contains("a `HashMap` keyed by `Point`"), "the refusal names the map and the key: {stderr}");
    assert!(stderr.contains("BUSTY002"), "the refusal carries its code: {stderr}");
}

const HAND_EQ: &str = r#"
use std::collections::HashMap;

#[derive(Hash)]
struct Wide {
    x: i64,
    y: i64,
}

impl PartialEq for Wide {
    fn eq(&self, other: &Wide) -> bool {
        self.x == other.x
    }
}

impl Eq for Wide {}

fn main() {
    let mut table: HashMap<Wide, i64> = HashMap::new();
    table.insert(Wide { x: 1, y: 2 }, 3);
    println!("{}", table.len());
}
"#;

/// A hand-written `Eq` that compares fewer fields than the layout holds is the
/// same hole from the other side: the bytes are not its equality. The marker is
/// written by the derive, so this key has none and the table refuses it.
#[test]
fn a_key_whose_equality_was_written_by_hand_is_refused() {
    let (status, _, stderr) = build(HAND_EQ, "hand-eq");
    assert_eq!(status, Some(1), "a hand-written equality is refused; stderr: {stderr}");
    assert!(stderr.contains("a `HashMap` keyed by `Wide`"), "the refusal names the map and the key: {stderr}");
}
