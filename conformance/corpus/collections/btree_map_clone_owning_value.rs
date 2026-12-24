// kind = "pass"
// stdout = "3\na=one\nb=2\n"
// exit = 0
// ---
// `clone` on a table whose values own buffers through an enum's derived
// `Clone`: each value is cloned through its own impl, not byte-copied into two
// owners of one buffer.
use std::collections::BTreeMap;

#[derive(Clone)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

fn main() {
    let mut m: BTreeMap<String, Val> = BTreeMap::new();
    m.insert(String::from("a"), Val::Text(String::from("one")));
    m.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("y")]));
    m.insert(String::from("c"), Val::Num(7));
    let c = m.clone();
    println!("{}", c.len());
    match c.get("a") {
        Some(v) => match v {
            Val::Text(t) => println!("a={}", t),
            _ => println!("a=other"),
        },
        None => println!("a=none"),
    }
    match c.get("b") {
        Some(v) => match v {
            Val::List(l) => println!("b={}", l.len()),
            _ => println!("b=other"),
        },
        None => println!("b=none"),
    }
}
