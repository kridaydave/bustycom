// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `std::collections::HashSet` was a `refuse` case — "`std::collections` ships as
// a module and `HashSet` is not built in it" — and the item exists now, so the
// claim moves with it. A set is `HashMap`'s table at value width 0: the same
// open-addressing runtime, the same FNV-1a hash, and the element in the key
// column with nothing beside it.
//
// The binding is annotated because `HashSet::new()` names neither its element nor
// its hasher; rustc infers the element from the later `insert` and this build's
// inference does not, which is the same `E0282` `HashMap::new()` and
// `BTreeSet::new()` already answer. `std_hashset` is the case this one is the
// smallest form of.
// ---
use std::collections::HashSet;

fn main() {
    let mut seen: HashSet<i32> = HashSet::new();
    seen.insert(1i32);
    println!("{}", seen.len());
}
