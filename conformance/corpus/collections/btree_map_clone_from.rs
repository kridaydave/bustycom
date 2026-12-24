// kind = "pass"
// stdout = "dst=2 src=2\ndst.a=one\ndst.b=two\nsrc.a=one\nsrc.b=two\ndst.n=0 src.n=0\nsrc-a=uno\ndst-a=none\ndst.z=zed\n"
// exit = 0
// ---
// `clone_from` on a `BTreeMap`: the destination's old entries are released and
// replaced by a copy of the source, which keeps its own buffers.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("a"), String::from("one"));
    m.insert(String::from("b"), String::from("two"));
    let mut dst: BTreeMap<String, String> = BTreeMap::new();
    dst.insert(String::from("x"), String::from("gone"));
    dst.insert(String::from("a"), String::from("stale"));
    dst.clone_from(&m);
    println!("dst={} src={}", dst.len(), m.len());
    match dst.get("a") {
        Some(v) => println!("dst.a={}", v),
        None => println!("dst.a=none"),
    }
    match dst.get("b") {
        Some(v) => println!("dst.b={}", v),
        None => println!("dst.b=none"),
    }
    match m.get("a") {
        Some(v) => println!("src.a={}", v),
        None => println!("src.a=none"),
    }
    match m.get("b") {
        Some(v) => println!("src.b={}", v),
        None => println!("src.b=none"),
    }
    let n: BTreeMap<String, String> = BTreeMap::new();
    dst.clone_from(&n);
    println!("dst.n={} src.n={}", dst.len(), n.len());
    m.insert(String::from("a"), String::from("uno"));
    dst.insert(String::from("z"), String::from("zed"));
    match m.get("a") {
        Some(v) => println!("src-a={}", v),
        None => println!("src-a=none"),
    }
    match dst.get("a") {
        Some(v) => println!("dst-a={}", v),
        None => println!("dst-a=none"),
    }
    match dst.get("z") {
        Some(v) => println!("dst.z={}", v),
        None => println!("dst.z=none"),
    }
}
