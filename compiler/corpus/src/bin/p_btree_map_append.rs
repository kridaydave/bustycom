// `self.map.append(&mut other.map)` through a generic impl — serde_json
// 1.0.157's `Map<String, Value>` shape where both receivers are open
// applications. The source is emptied and the destination keeps both tables'
// values, with the source's value winning a duplicate key.
use std::collections::BTreeMap;

struct Map<K, V> {
    map: BTreeMap<K, V>,
}

impl Map<String, String> {
    fn new() -> Map<String, String> {
        Map { map: BTreeMap::new() }
    }
    fn insert(&mut self, k: String, v: String) {
        self.map.insert(k, v);
    }
    fn append_from(&mut self, other: &mut Map<String, String>) {
        self.map.append(&mut other.map);
    }
    fn len(&self) -> usize {
        self.map.len()
    }
    fn get(&self, key: &str) -> Option<&String> {
        self.map.get(key)
    }
}

fn main() {
    let mut a = Map::new();
    a.insert(String::from("b"), String::from("two"));
    a.insert(String::from("d"), String::from("four"));
    let mut b = Map::new();
    b.insert(String::from("a"), String::from("one"));
    b.insert(String::from("d"), String::from("FOUR"));
    a.append_from(&mut b);
    println!("{} {}", a.len(), b.len());
    match a.get("d") {
        Some(v) => println!("d={}", v),
        None => println!("d=none"),
    }
    match b.get("a") {
        Some(v) => println!("a={}", v),
        None => println!("a=none"),
    }
}
