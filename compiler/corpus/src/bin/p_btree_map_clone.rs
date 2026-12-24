// `self.map.clone()` through a generic impl — serde_json 1.0.157's
// `Map<String, Value>` shape. The clone owns its keys and its enum values.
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
    fn cloned(&self) -> Map<String, Val> {
        Map { map: self.map.clone() }
    }
}

fn main() {
    let mut z: BTreeMap<String, Val> = BTreeMap::new();
    z.insert(String::from("a"), Val::Text(String::from("one")));
    z.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("y")]));
    let m = Map { map: z };
    let d = m.cloned();
    println!("{} {}", m.map.len(), d.map.len());
    match d.map.get("a") {
        Some(v) => match v {
            Val::Text(t) => println!("a={}", t),
            _ => println!("a=other"),
        },
        None => println!("a=none"),
    }
}
