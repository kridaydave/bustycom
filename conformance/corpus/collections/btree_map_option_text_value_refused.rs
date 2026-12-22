// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// A buffer behind a tag: `Some` owns the `String`, and the value glue walks the tag
// before the payload exactly as it does at a dropped local, so the buffer goes with
// the entry. One layout further in than the bare `String` value, and it was the
// same gate.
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
