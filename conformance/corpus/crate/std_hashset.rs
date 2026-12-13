// kind = "pass"
// stdout = "2 true false\n"
// exit = 0
//
// `std::collections::HashSet` was a `refuse` case — the table was `HashMap`'s and
// a set is that table at value width 0, so the item exists now and the claim moves
// with it. Unlike a sorted set, a set's iteration order is not part of its
// contract, so this case prints only what a model must match exactly — the count
// after a duplicate insert, and both `contains` answers — and never the order,
// which rustc does not promise either.
//
// The duplicate is the point: a set that stored it twice would print 3, and one
// that compared keys by their address or by a struct's padding would answer the
// second `contains` wrongly.
//
// The binding is annotated because `HashSet::new()` names neither its element nor
// its hasher; rustc infers the element from the first `insert` and this build's
// inference does not — the same `E0282` `HashMap::new()` answers.
// ---
use std::collections::HashSet;

fn main() {
    let mut s: HashSet<i32> = HashSet::new();
    s.insert(1);
    s.insert(2);
    s.insert(2);
    println!("{} {} {}", s.len(), s.contains(&2), s.contains(&9));
}
