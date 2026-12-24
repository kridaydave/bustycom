// kind = "pass"
// stdout = "2 3\nm.a=uno\nc.a=one\nc.z=zed\ntrue\n"
// exit = 0
// ---
// `clone` on a `BTreeMap` with owned keys and values: the copy has its own
// buffers, so mutating either table leaves the other alone, and an empty table
// clones to an empty one.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("b"), String::from("two"));
    m.insert(String::from("a"), String::from("one"));
    let mut c = m.clone();
    m.insert(String::from("a"), String::from("uno"));
    c.insert(String::from("z"), String::from("zed"));
    println!("{} {}", m.len(), c.len());
    match m.get("a") {
        Some(v) => println!("m.a={}", v),
        None => println!("m.a=none"),
    }
    match c.get("a") {
        Some(v) => println!("c.a={}", v),
        None => println!("c.a=none"),
    }
    match c.get("z") {
        Some(v) => println!("c.z={}", v),
        None => println!("c.z=none"),
    }
    let empty: BTreeMap<String, String> = BTreeMap::new();
    let e = empty.clone();
    println!("{}", e.is_empty());
}
