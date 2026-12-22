// kind = "pass"
// stdout = "0\n"
// exit = 0
//
// TLDR: `VecDeque::default()` is the empty ring — rustc's `Default` for a ring is
// `new()`, and this table is where the ring is built.
//
// The table refused `default` by name under `BUSTY002` while `BTreeMap::default()`
// and `BTreeSet::default()` compiled: two containers' tables answered the same
// constructor two ways. A program that names the trait's method instead of the
// inherent one was told the type had no such constructor.
// ---
use std::collections::VecDeque;

fn main() {
    let q: VecDeque<u8> = VecDeque::default();
    println!("{}", q.len());
}
