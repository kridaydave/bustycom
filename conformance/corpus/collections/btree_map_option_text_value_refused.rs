// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `BTreeMap` of `Option<String>` values"
// stdout = "1\n"
// exit = 0
// ---
// A buffer behind a tag: `Some` releases the `String` and the table's free never
// reads the tag, so the buffer goes with the block. The same question as the bare
// `String` value, one layout further in, and it asks the same gate.

use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<&str, Option<String>> = BTreeMap::new();
    m.insert("k", Some(String::from("v")));
    println!("{}", m.len());
}
