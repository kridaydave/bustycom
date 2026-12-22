// A `BTreeMap` whose values own buffers: `insert`, `get`, an `insert` that
// displaces and answers the value it replaced, and a `remove` that gives one back.
// The table's release runs the value's own glue over its column, which is what
// makes serde_json 1.0.157's `Map<String, Value>` a table this build can hold.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("a"), String::from("one"));
    m.insert(String::from("b"), String::from("two"));
    println!("{}", m.len());
    match m.get("a") {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }
    let old = m.insert(String::from("a"), String::from("uno"));
    match old {
        Some(v) => println!("old {}", v),
        None => println!("old none"),
    }
    let taken = m.remove("b");
    match taken {
        Some(v) => println!("taken {}", v),
        None => println!("taken none"),
    }
    println!("{}", m.len());
}
