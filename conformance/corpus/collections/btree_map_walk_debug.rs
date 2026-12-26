// kind = "pass"
// stdout = "Iter { iter: [(\"a\", 1), (\"b\", 2)] }\n[(\"a\", 1), (\"b\", 2)]\n[\"a\", \"b\"]\n[1, 2]\n[(\"a\", 1), (\"b\", 2)]\n[1, 2]\n[]\n"
// exit = 0
// ---
// `{:?}` on a `btree_map` walk prints the entries still between its two
// cursors as a list — rustc's `Debug` for the seven walks. serde_json's
// `#[derive(Debug)]` on its own `map::Iter` wrapper writes it at `map.rs:1067`:
// the field is a `btree_map::Iter`, so the derived body formats it through its
// own `Debug`. A pair for the entry walks, the key or the value for the column
// walks, and `[]` for an exhausted range.
use std::collections::btree_map;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
struct Iter<'a> {
    iter: btree_map::Iter<'a, String, i64>,
}

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    m.insert(String::from("a"), 1);
    m.insert(String::from("b"), 2);
    let wrapped = Iter { iter: m.iter() };
    let again = wrapped.clone();
    println!("{:?}", again);
    let it: btree_map::Iter<String, i64> = m.iter();
    println!("{:?}", it);
    println!("{:?}", m.keys());
    println!("{:?}", m.values());
    let owned = m.clone();
    println!("{:?}", owned.into_iter());
    let owned2 = m.clone();
    println!("{:?}", owned2.into_values());
    let empty: BTreeMap<String, i64> = BTreeMap::new();
    println!("{:?}", empty.keys());
}
