// kind = "pass"
// stdout = "a\nb\nnone\n0 left\n"
// exit = 0
//
// `btree_map::Keys` — `map.keys()` as a value. The item is `&String`, rustc's,
// which is the reference to the key's own three words rather than the `&str` view
// a `for` loop over the map binds. Keys come out in key order.
// ---
use std::collections::{btree_map, BTreeMap};

struct Keys<'a> {
    iter: btree_map::Keys<'a, String, u8>,
}

fn main() {
    let mut m: BTreeMap<String, u8> = BTreeMap::new();
    m.insert("b".to_string(), 2);
    m.insert("a".to_string(), 1);
    let mut ks = Keys { iter: m.keys() };
    match ks.iter.next() {
        Some(k) => println!("{}", k),
        None => println!("none"),
    }
    match ks.iter.next() {
        Some(k) => println!("{}", k),
        None => println!("none"),
    }
    match ks.iter.next() {
        Some(k) => println!("{}", k),
        None => println!("none"),
    }
    println!("{} left", ks.iter.len());
}
