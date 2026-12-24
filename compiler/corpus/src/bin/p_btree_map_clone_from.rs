// `self.map.clone_from(&source.map)` through a generic impl — serde_json
// 1.0.157's `Map<String, Value>` shape where both receivers are open
// applications. The destination's old entries are released and the source
// keeps its own buffers.
use std::collections::BTreeMap;

#[derive(Clone)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

struct Map<K, V> {
    map: BTreeMap<K, V>,
}

impl Map<String, Val> {
    fn new() -> Map<String, Val> {
        Map { map: BTreeMap::new() }
    }
    fn insert(&mut self, k: String, v: Val) {
        self.map.insert(k, v);
    }
    fn clone_from(&mut self, source: &Map<String, Val>) {
        self.map.clone_from(&source.map);
    }
    fn len(&self) -> usize {
        self.map.len()
    }
    fn get(&self, key: &str) -> Option<&Val> {
        self.map.get(key)
    }
}

fn main() {
    let mut a = Map::new();
    a.insert(String::from("old"), Val::List(vec![String::from("x"), String::from("y")]));
    let mut b = Map::new();
    b.insert(String::from("k"), Val::Text(String::from("one")));
    b.insert(String::from("m"), Val::Num(7));
    a.clone_from(&b);
    println!("{} {}", a.len(), b.len());
    match a.get("k") {
        Some(v) => match v {
            Val::Text(t) => println!("k={}", t),
            _ => println!("k=other"),
        },
        None => println!("k=none"),
    }
    match b.get("k") {
        Some(v) => match v {
            Val::Text(t) => println!("bk={}", t),
            _ => println!("bk=other"),
        },
        None => println!("bk=none"),
    }
    let empty = Map::new();
    a.clone_from(&empty);
    println!("{} {}", a.len(), empty.len());
}
