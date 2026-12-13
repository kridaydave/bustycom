// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `alloc::collections::BTreeSet` is the set `std::collections::BTreeSet` re-exports.
// The duplicate `insert` is the point -- a set that stored it twice would print 3.
// ---
extern crate alloc;
use alloc::collections::BTreeSet;

fn main() {
    let mut seen: BTreeSet<i64> = BTreeSet::new();
    seen.insert(4);
    seen.insert(4);
    seen.insert(9);
    println!("{}", seen.len());
}
