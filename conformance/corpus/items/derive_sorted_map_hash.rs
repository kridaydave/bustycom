// kind = "pass"
// stdout = "1202404466650902415\n1202404466650902415\ntrue\n7552891584546343226\ntrue\nfalse\nfalse\n"
// exit = 0
//
// A `BTreeMap` inside a `#[derive(Hash)]`: serde_json's `Value` carries
// `Map<String, Value>`, whose `Hash` is a hand-written impl mixing its
// `BTreeMap`, so both halves are here — the table's own `hash` and the derive's
// field.
//
// The numbers are `DefaultHasher`'s, which rustc keys with nothing, so every
// line pins the bytes each impl feeds the sink:
//   1  a table mixes its length and then each entry in key order, as rustc's
//      `write_length_prefix(self.len())` and `impl Hash for BTreeMap`
//   2  the same entries, inserted the other way round, mix the same bytes —
//      the table's order is the key order and not the program's
//   3  and so the two hash equal
//   4  a derived `Doc` mixes its map field through the table's impl and then
//      its `Vec<String>` through the sequence's
//   5  a `Doc` built by reordering the insertions hash-equals it, which is the
//      property a map's `Hash` exists to keep
//   6  one more entry moves the hash
//   7  and so does a different element in the vector beside it
//
// A build whose derive refused this field (`BUSTY002: … hashes an integer, a
// `char`, a `bool`, a `&str`, a `String` and a type with its own `Hash` impl`)
// is what this case was written for.
// ---
use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Hash)]
struct Doc {
    fields: BTreeMap<String, u64>,
    tags: Vec<String>,
}

fn ab() -> BTreeMap<String, u64> {
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    map.insert(String::from("alpha"), 1);
    map.insert(String::from("beta"), 2);
    map
}

fn ba() -> BTreeMap<String, u64> {
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    map.insert(String::from("beta"), 2);
    map.insert(String::from("alpha"), 1);
    map
}

fn abc() -> BTreeMap<String, u64> {
    let mut map = ab();
    map.insert(String::from("gamma"), 3);
    map
}

fn map_hash(map: &BTreeMap<String, u64>) -> u64 {
    let mut state = DefaultHasher::new();
    map.hash(&mut state);
    state.finish()
}

fn doc_hash(doc: &Doc) -> u64 {
    let mut state = DefaultHasher::new();
    doc.hash(&mut state);
    state.finish()
}

fn main() {
    let doc = Doc { fields: ab(), tags: vec![String::from("one")] };
    let other = Doc { fields: ba(), tags: vec![String::from("one")] };
    let longer = Doc { fields: abc(), tags: vec![String::from("one")] };
    let retagged = Doc { fields: ab(), tags: vec![String::from("two")] };
    println!("{}", map_hash(&ab()));
    println!("{}", map_hash(&ba()));
    println!("{}", map_hash(&ab()) == map_hash(&ba()));
    println!("{}", doc_hash(&doc));
    println!("{}", doc_hash(&doc) == doc_hash(&other));
    println!("{}", doc_hash(&doc) == doc_hash(&longer));
    println!("{}", doc_hash(&doc) == doc_hash(&retagged));
}
