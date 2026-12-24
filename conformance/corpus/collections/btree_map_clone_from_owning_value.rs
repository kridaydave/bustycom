// kind = "pass"
// stdout = "2\nd=one\nsrc-list=1\nd-list=1\n"
// exit = 0
// ---
// `clone_from` on a table whose values own buffers through an enum's derived
// `Clone`: the destination's old value is released once and each source value
// is cloned through its own impl, leaving the source intact.
use std::collections::BTreeMap;

#[derive(Clone)]
enum Val {
    Num(i64),
    Text(String),
    List(Vec<String>),
}

fn main() {
    let mut src: BTreeMap<String, Val> = BTreeMap::new();
    src.insert(String::from("d"), Val::Text(String::from("one")));
    src.insert(String::from("e"), Val::List(vec![String::from("x")]));
    let mut dst: BTreeMap<String, Val> = BTreeMap::new();
    dst.insert(String::from("d"), Val::List(vec![String::from("old"), String::from("heap")]));
    dst.insert(String::from("f"), Val::Text(String::from("dropped")));
    dst.clone_from(&src);
    println!("{}", dst.len());
    match dst.get("d") {
        Some(v) => match v {
            Val::Text(t) => println!("d={}", t),
            _ => println!("d=other"),
        },
        None => println!("d=none"),
    }
    match src.get("e") {
        Some(v) => match v {
            Val::List(l) => println!("src-list={}", l.len()),
            _ => println!("src-list=other"),
        },
        None => println!("src-list=none"),
    }
    match dst.get("e") {
        Some(v) => match v {
            Val::List(l) => println!("d-list={}", l.len()),
            _ => println!("d-list=other"),
        },
        None => println!("d-list=none"),
    }
}
