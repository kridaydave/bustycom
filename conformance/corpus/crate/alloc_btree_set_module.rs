// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `alloc::collections::btree_set` is the module `BTreeSet` is declared in, and
// `quote` writes it: `use alloc::collections::btree_set::{self, BTreeSet};`
// (`src/runtime.rs:77`). The table re-exports alone left the module unresolvable, so
// the import refused on its first half while `BTreeSet` beside it resolved — the same
// shape `alloc_btree_map_module` pins one module over.
//
// The walk is still not built: this build types `set.iter()` as the borrow it is and
// refuses a `for` over one, so `btree_set::Iter` names nothing here and a program
// that names it is refused by name rather than answered with a type that would not be
// an `Iterator`.
// ---
extern crate alloc;

use alloc::collections::btree_set::{self, BTreeSet};

fn main() {
    let mut set: BTreeSet<u8> = BTreeSet::new();
    set.insert(7);
    let _through_the_module: btree_set::BTreeSet<u8> = BTreeSet::new();
    println!("{}", set.len());
}
