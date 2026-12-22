// The owning walks over a value column that owns buffers: `for (k, v) in map` takes
// each entry out for the binding, and `into_values()` stepped with `next` moves one
// value at a time. Both leave the table's release nothing to free twice, which is
// what the emptied slot is for.
use std::collections::{btree_map, BTreeMap};

struct IntoValues {
    iter: btree_map::IntoValues<String, Vec<u8>>,
}

fn main() {
    let mut m: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    m.insert(String::from("x"), vec![1u8, 2, 3]);
    m.insert(String::from("y"), vec![4u8, 5]);
    for (k, v) in m {
        println!("{} {}", k.len(), v.len());
    }
    let mut n: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    n.insert(String::from("p"), vec![7u8]);
    let mut iv = IntoValues { iter: n.into_values() };
    loop {
        match iv.iter.next() {
            Some(v) => println!("{}", v.len()),
            None => break,
        }
    }
}
