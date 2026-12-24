// A table compared against another table through a generic impl — serde_json
// 1.0.157's `self.map.eq(&other.map)` shape, with owned keys and enum values
// whose derived `PartialEq` decides equal entries.
use std::collections::BTreeMap;

#[derive(Clone, PartialEq)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

struct Map<K, V> {
    map: BTreeMap<K, V>,
}

impl PartialEq for Map<String, Val> {
    fn eq(&self, other: &Self) -> bool {
        self.map.eq(&other.map)
    }
}

impl Map<String, Val> {
    fn new() -> Map<String, Val> {
        Map { map: BTreeMap::new() }
    }

    fn insert(&mut self, k: String, v: Val) {
        self.map.insert(k, v);
    }
}

fn main() {
    let mut a = Map::new();
    a.insert(String::from("a"), Val::Text(String::from("one")));
    a.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("y")]));
    let mut b = Map::new();
    b.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("y")]));
    b.insert(String::from("a"), Val::Text(String::from("one")));
    let mut c = Map::new();
    c.insert(String::from("a"), Val::Text(String::from("one")));
    c.insert(String::from("b"), Val::Num(2));
    println!("{} {} {}", a.eq(&b), a == b, a.eq(&c));
    println!("{}", a.eq(&a));
}
