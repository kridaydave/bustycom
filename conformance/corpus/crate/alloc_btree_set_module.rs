// kind = "pass"
// stdout = "1\n1\n"
// exit = 0
//
// `alloc::collections::btree_set` is a module a program can name, not only the
// table beside it: `quote` writes `use alloc::collections::btree_set::{self,
// BTreeSet};` (`src/runtime.rs:77`) and reaches its walk through the module. The
// table re-exports alone left that path unresolvable, so the import refused on its
// first half while `BTreeSet` beside it resolved.
//
// What is inside is smaller than rustc's and by name: `Iter` is the one walk this
// build declares, so `btree_set::IntoIter` is a name the import does not have.
// ---
extern crate alloc;

use alloc::collections::{btree_set, BTreeSet};

fn main() {
    let mut set: BTreeSet<i64> = BTreeSet::new();
    set.insert(7);
    set.insert(7);
    println!("{}", set.len());
    let walk: btree_set::Iter<i64> = set.iter();
    println!("{}", walk.len());
}
