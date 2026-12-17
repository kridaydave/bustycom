// kind = "pass"
// stdout = "10\n30\n1 left\n"
// exit = 0
//
// `btree_map::Values` — `map.values()` as a value, in key order. `next_back` takes
// the last one, so a walk read from both ends meets in the middle.
// ---
use std::collections::{btree_map, BTreeMap};

struct Values<'a> {
    iter: btree_map::Values<'a, String, u8>,
}

fn main() {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("a".to_string(), 10);
    m.insert("b".to_string(), 20);
    m.insert("c".to_string(), 30);
    let mut vs = Values { iter: m.values() };
    match vs.iter.next() {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }
    match vs.iter.next_back() {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }
    println!("{} left", vs.iter.len());
}
