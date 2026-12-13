// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `alloc::collections::btree_map` is a module a program can name, not only the
// items beside it: serde_json writes `use alloc::collections::{btree_map,
// BTreeMap};` (`src/map.rs:29`) and reaches its entry types through the module.
// The four table re-exports alone left that path unresolvable, so the import
// refused on its first half while `BTreeMap` beside it resolved.
//
// What is inside is smaller than rustc's, and by name: `btree_map::BTreeEntry` is
// the entry this build declares, and `Entry`, `VacantEntry`, `OccupiedEntry` and
// the iterators are not built at all — a program naming one is refused by name
// rather than answered with a type that is not the one it asked for.
// ---
extern crate alloc;

use alloc::collections::{btree_map, BTreeMap};

fn main() {
    let mut map: BTreeMap<String, i64> = BTreeMap::new();
    map.insert("a".to_string(), 1);
    println!("{}", map.len());
}
