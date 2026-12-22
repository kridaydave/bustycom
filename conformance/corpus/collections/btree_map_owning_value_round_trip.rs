// kind = "pass"
// stdout = "2\none\nold one\ntaken two\n1\n"
// exit = 0
// ---
// A `BTreeMap<String, String>` used the way a caller uses one: `insert` twice, a
// lookup through `get`, an `insert` that replaces and answers the value it
// displaced, a `remove` that gives one back, and the length after each. Every value
// here owns a buffer, which is what the table's release now runs a value's glue for.
//
// This is serde_json 1.0.157's `Map<String, Value>` at the width that needs no
// other wall: the crate's own map is refused one method further on (`clear`), which
// is the next row's work and not this one's.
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
