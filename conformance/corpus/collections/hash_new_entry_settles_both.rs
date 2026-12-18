// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// TLDR: the entry rule on a `HashMap`, whose `Entry` is a different pair of rows
// from the tree's: the probe an entry holds answers the value's address, and the
// value's type is still open when the probe is built.
// ---
use std::collections::HashMap;

fn main() {
    let mut counts = HashMap::new();
    counts.entry("a").or_insert(3u32);
    counts.insert("b", 4u32);
    println!("{}", counts.len());
}
