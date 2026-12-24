// kind = "pass"
// stdout = "4 0\na=one\nd=FOUR\ntrue\n1 4\ne=five\n"
// exit = 0
// ---
// `append` on two tables that both own their key and value buffers: the keys
// and values move into the destination, a key present in both keeps the
// destination's slot and takes the source's value, and the source's slots are
// emptied so its release cannot give any buffer back twice. The source is
// reusable afterwards.
use std::collections::BTreeMap;

fn main() {
    let mut a: BTreeMap<String, String> = BTreeMap::new();
    let mut b: BTreeMap<String, String> = BTreeMap::new();
    a.insert(String::from("b"), String::from("two"));
    a.insert(String::from("d"), String::from("four"));
    b.insert(String::from("a"), String::from("one"));
    b.insert(String::from("c"), String::from("three"));
    b.insert(String::from("d"), String::from("FOUR"));
    a.append(&mut b);
    println!("{} {}", a.len(), b.len());
    match a.get("a") {
        Some(v) => println!("a={}", v),
        None => println!("a=none"),
    }
    match a.get("d") {
        Some(v) => println!("d={}", v),
        None => println!("d=none"),
    }
    println!("{}", b.is_empty());
    b.insert(String::from("e"), String::from("five"));
    println!("{} {}", b.len(), a.len());
    match b.get("e") {
        Some(v) => println!("e={}", v),
        None => println!("e=none"),
    }
}
