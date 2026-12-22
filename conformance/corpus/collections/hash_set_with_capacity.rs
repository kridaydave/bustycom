// kind = "pass"
// stdout = "1 true\n"
// exit = 0
//
// TLDR: `HashSet::with_capacity(n)` beside its map's: the same table at value
// width 0, built with a reserve hint this build reads and does not act on.
//
// The hint cannot be observed — `capacity()` is refused by name — so the set a
// program reads back is the empty one `new()` builds, then the one entry `insert`
// put in it.
// ---
use std::collections::HashSet;

fn main() {
    let mut seen: HashSet<u32> = HashSet::with_capacity(4);
    seen.insert(7u32);
    println!("{} {}", seen.len(), seen.contains(&7u32));
}
