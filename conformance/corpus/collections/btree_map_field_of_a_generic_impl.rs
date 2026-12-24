// kind = "pass"
// stdout = "0\ntrue\nfalse\n1\n"
// exit = 0
// ---
// A table reached through a field of an instantiated impl, which is how serde_json
// 1.0.157 writes every one of `Map`'s methods: `self.map` inside
// `impl Map<String, Value>` is `BTreeMap<K, V>` read at that impl's arguments — an
// open application, `Ty::App`, and neither a declared type's def nor a reference.
// A dispatch that matched the receiver as `Ty::Adt`/`Ty::Ref` only never reached the
// table's method table and answered `no method named … found for struct
// BTreeMap<String, Value>`, a sentence about a method the table does have.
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
    println!("{}", m.len());
    m.clear();
}
