// kind = "pass"
// stdout = "{\"k\": Num(7), \"l\": List([\"x\", \"y\"]), \"t\": Text(\"one\")}\n{\n    \"k\": Num(\n        7,\n    ),\n    \"l\": List(\n        [\n            \"x\",\n            \"y\",\n        ],\n    ),\n    \"t\": Text(\n        \"one\",\n    ),\n}\n"
// exit = 0
// ---
// `{:?}` and `{:#?}` of a `BTreeMap<String, Val>` whose values own buffers through an enum's derived `Debug`: each value prints through its own impl in key order.
use std::collections::BTreeMap;

#[derive(Debug)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

fn main() {
    let mut z: BTreeMap<String, Val> = BTreeMap::new();
    z.insert(String::from("t"), Val::Text(String::from("one")));
    z.insert(String::from("k"), Val::Num(7));
    z.insert(String::from("l"), Val::List(vec![String::from("x"), String::from("y")]));
    println!("{:?}", z);
    println!("{:#?}", z);
}
