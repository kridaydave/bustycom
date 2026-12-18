// kind = "pass"
// stdout = "2 true\n"
// exit = 0
//
// TLDR: the same rule on a `HashMap`, which is a second type here rather than the
// same one under another name: its key is hashed where the tree's is ordered, so
// the two constructors are two paths and both owed the same open arguments.
//
// The key is an integer and the lookup passes it by reference, which is what makes
// this the settled-argument path rather than the earlier `&str` one.
// ---
use std::collections::HashMap;

fn main() {
    let mut counts = HashMap::new();
    counts.insert(3u32, 1u8);
    counts.insert(4u32, 2u8);
    println!("{} {}", counts.len(), counts.contains_key(&4u32));
}
