// kind = "pass"
// stdout = "0 0\n"
// exit = 0
//
// TLDR: a crate that binds the module — `use std::collections;` then
// `collections::BTreeMap::new()` — writes the same constructor a third way.
//
// The qualifier resolves through the module a block's `use` bound and then through
// the path below it, so the constructor table reads the type the two spellings
// name. A map and a deque in one file, because the shape is the qualifier and the
// two must not disagree about it.
// ---
use std::collections;

fn main() {
    let m: collections::BTreeMap<&str, u8> = collections::BTreeMap::new();
    let q: collections::VecDeque<u8> = collections::VecDeque::new();
    println!("{} {}", m.len(), q.len());
}
