// kind = "pass"
// stdout = "3\n2\n"
// exit = 0
// ---
// `map.into_values()` over a value column that owns buffers, walked the way this
// build reads a walk: as a value held in a local and stepped with `next`. Each step
// moves a value out of the table for the binding, so the slot it came from must be
// emptied — the table's own release runs after the loop, and a slot left filled
// would be freed twice, once by the walk and once by the table.
use std::collections::{btree_map, BTreeMap};

struct IntoValues {
    iter: btree_map::IntoValues<String, Vec<u8>>,
}

fn main() {
    let mut m: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    m.insert(String::from("x"), vec![1u8, 2, 3]);
    m.insert(String::from("y"), vec![4u8, 5]);
    let mut iv = IntoValues { iter: m.into_values() };
    loop {
        match iv.iter.next() {
            Some(v) => println!("{}", v.len()),
            None => break,
        }
    }
}
