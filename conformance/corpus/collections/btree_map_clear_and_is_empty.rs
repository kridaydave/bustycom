// kind = "pass"
// stdout = "false\ntrue\n0\n1\n"
// exit = 0
// ---
// `clear` and `is_empty` on a table whose values own buffers. `clear` gives every
// entry back — the values through their own glue, the keys through the table's —
// and keeps the columns, so the table is usable again afterwards; `is_empty` is the
// length against zero, the shape `Vec::is_empty` and `BTreeSet::is_empty` already
// use, and nothing new is emitted for it.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("a"), String::from("one"));
    m.insert(String::from("b"), String::from("two"));
    println!("{}", m.is_empty());
    m.clear();
    println!("{}", m.is_empty());
    println!("{}", m.len());
    m.insert(String::from("c"), String::from("three"));
    println!("{}", m.len());
}
