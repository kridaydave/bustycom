// kind = "pass"
// stdout = "first\n1\n"
// exit = 0
// ---
// `entry(k).or_insert(v)` twice on the same key, with a value that owns a buffer.
// The second call's value is never stored — an existing entry keeps what it had — so
// the line that offered it must release it; without that branch the second
// `String::from` is a buffer nothing owns.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.entry(String::from("a")).or_insert(String::from("first"));
    m.entry(String::from("a")).or_insert(String::from("second"));
    match m.get("a") {
        Some(v) => println!("{}", v),
        None => println!("none"),
    }
    println!("{}", m.len());
}
