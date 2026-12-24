// A table reached through a field of an instantiated impl — serde_json 1.0.157's
// `self.map` inside `impl Map<String, Value>`, which is `BTreeMap<K, V>` read at
// that impl's arguments (`Ty::App`). `insert`, `len`, `is_empty` and `clear` all
// dispatch on it, and `clear` gives every value's buffer back.
use std::collections::BTreeMap;

struct Map<K, V> {
    map: BTreeMap<K, V>,
}

impl Map<String, String> {
    fn new() -> Map<String, String> {
        Map { map: BTreeMap::new() }
    }

    fn insert(&mut self, k: String, v: String) -> Option<String> {
        self.map.insert(k, v)
    }

    fn len(&self) -> usize {
        self.map.len()
    }

    fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    fn clear(&mut self) {
        self.map.clear()
    }
}

fn main() {
    let mut m: Map<String, String> = Map::new();
    println!("{}", m.len());
    let old = m.insert(String::from("a"), String::from("one"));
    println!("{}", old.is_none());
    println!("{}", m.is_empty());
    m.clear();
    println!("{}", m.len());
}
