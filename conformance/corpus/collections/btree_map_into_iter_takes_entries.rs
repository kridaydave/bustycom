// kind = "pass"
// stdout = "a 1\nb 2\nnone\n"
// exit = 0
//
// `btree_map::IntoIter` — `map.into_iter()` as a value. The item is `(K, V)` by
// value: the key's buffer moves out of the table exactly once, and the table's own
// release gives back only the entries the walk never reached.
// ---
use std::collections::{btree_map, BTreeMap};

struct IntoIter {
    iter: btree_map::IntoIter<String, u8>,
}

fn build() -> BTreeMap<String, u8> {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("a".to_string(), 1);
    m.insert("b".to_string(), 2);
    m
}

fn main() {
    let m = build();
    let mut it = IntoIter { iter: m.into_iter() };
    match it.iter.next() {
        Some((k, v)) => println!("{} {}", k, v),
        None => println!("none"),
    }
    match it.iter.next_back() {
        Some((k, v)) => println!("{} {}", k, v),
        None => println!("none"),
    }
    match it.iter.next() {
        Some((k, v)) => println!("{} {}", k, v),
        None => println!("none"),
    }
}
