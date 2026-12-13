// kind = "refuse"
// code = "BUSTY002"
// stdout = "2 true false\n"
// exit = 0
//
// `std::collections::HashSet` is not built. Unlike a sorted set, its iteration
// order is not part of its contract, so this case prints only what a model must
// match exactly — the count after a duplicate insert, and both `contains`
// answers — and never the order, which rustc does not promise either.
// ---
use std::collections::HashSet;

fn main() {
    let mut s = HashSet::new();
    s.insert(1);
    s.insert(2);
    s.insert(2);
    println!("{} {} {}", s.len(), s.contains(&2), s.contains(&9));
}
