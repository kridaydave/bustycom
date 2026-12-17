// kind = "pass"
// stdout = "10\n2\n30\n"
// exit = 0
//
// `btree_map::IntoValues` — `map.into_values()` as a value, in key order, with each
// value moved out rather than borrowed.
// ---
use std::collections::{btree_map, BTreeMap};

struct IntoValues {
    iter: btree_map::IntoValues<String, u8>,
}

fn main() {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("b".to_string(), 2);
    m.insert("c".to_string(), 30);
    m.insert("a".to_string(), 10);
    let mut iv = IntoValues { iter: m.into_values() };
    loop {
        match iv.iter.next() {
            Some(v) => println!("{}", v),
            None => break,
        }
    }
}
