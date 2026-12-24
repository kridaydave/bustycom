// kind = "pass"
// stdout = "true\nfalse\nfalse\nfalse\ntrue\n"
// exit = 0
// ---
// `eq` on a table whose values own buffers through an enum's derived
// `PartialEq`: each value is compared through its own impl, so a `String` or a
// `Vec<String>` with the same content compares equal and a different payload or
// a different variant does not, with no byte copy of the value's header.
use std::collections::BTreeMap;

#[derive(PartialEq)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

fn main() {
    let mut a: BTreeMap<String, Val> = BTreeMap::new();
    a.insert(String::from("a"), Val::Text(String::from("one")));
    a.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("y")]));
    a.insert(String::from("c"), Val::Num(7));
    let mut b: BTreeMap<String, Val> = BTreeMap::new();
    b.insert(String::from("c"), Val::Num(7));
    b.insert(String::from("a"), Val::Text(String::from("one")));
    b.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("y")]));
    println!("{}", a.eq(&b));
    b.insert(String::from("b"), Val::List(vec![String::from("x"), String::from("z")]));
    println!("{}", a.eq(&b));
    b.insert(String::from("b"), Val::Text(String::from("x")));
    println!("{}", a.eq(&b));
    b.remove("b");
    println!("{}", a.eq(&b));
    let empty: BTreeMap<String, Val> = BTreeMap::new();
    let also: BTreeMap<String, Val> = BTreeMap::new();
    println!("{}", empty.eq(&also));
}
