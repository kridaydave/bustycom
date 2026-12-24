// kind = "pass"
// stdout = "3 0\nx=new\nz=zed\n"
// exit = 0
// ---
// `append` over a value type that owns a buffer through its own drop glue: a
// colliding key's destination value is released by the struct's glue before the
// source's value takes its slot.
use std::collections::BTreeMap;

struct Payload {
    name: String,
}

fn main() {
    let mut a: BTreeMap<String, Payload> = BTreeMap::new();
    let mut b: BTreeMap<String, Payload> = BTreeMap::new();
    a.insert(String::from("x"), Payload { name: String::from("old") });
    a.insert(String::from("y"), Payload { name: String::from("keep") });
    b.insert(String::from("x"), Payload { name: String::from("new") });
    b.insert(String::from("z"), Payload { name: String::from("zed") });
    a.append(&mut b);
    println!("{} {}", a.len(), b.len());
    match a.get("x") {
        Some(v) => println!("x={}", v.name),
        None => println!("x=none"),
    }
    match a.get("z") {
        Some(v) => println!("z={}", v.name),
        None => println!("z=none"),
    }
}
