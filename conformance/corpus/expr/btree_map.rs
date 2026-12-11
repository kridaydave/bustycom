// kind = "pass"
// stdout = "2\na\nfalse\n1=a\n3=c\n"
// exit = 0
// ---
use std::collections::BTreeMap;
fn main() {
    let mut m: BTreeMap<i64, &str> = BTreeMap::new();
    m.insert(3, "c");
    m.insert(1, "a");
    println!("{}", m.len());
    match m.get(&1) { Some(v) => println!("{}", v), None => println!("none") }
    println!("{}", m.contains_key(&9));
    for (k, v) in m.iter() { println!("{}={}", k, v); }
}
