// `Debug` for a `BTreeMap` through the shapes serde_json 1.0.157 writes: a
// manual `impl Debug for Map` forwarding `self.map.fmt(formatter)`, an owning
// enum value's derived `Debug`, and `{:?}` of a `BTreeMap<String, String>`.
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

struct Map<K, V> {
    map: BTreeMap<K, V>,
}

impl fmt::Debug for Map<String, Val> {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        self.map.fmt(formatter)
    }
}

fn main() {
    let mut s: BTreeMap<String, String> = BTreeMap::new();
    s.insert(String::from("b"), String::from("two"));
    s.insert(String::from("a"), String::from("line\nbreak"));
    s.insert(String::from("q\"x"), String::from("tab\there"));
    println!("{:?}", s);
    println!("{:#?}", s);

    let mut z: BTreeMap<String, Val> = BTreeMap::new();
    z.insert(String::from("t"), Val::Text(String::from("one")));
    z.insert(String::from("k"), Val::Num(7));
    z.insert(String::from("l"), Val::List(vec![String::from("x"), String::from("y")]));
    let m = Map { map: z };
    println!("{:?}", m);
    println!("{:#?}", m);
    let e: BTreeMap<String, Val> = BTreeMap::new();
    println!("{:?}", e);
}
