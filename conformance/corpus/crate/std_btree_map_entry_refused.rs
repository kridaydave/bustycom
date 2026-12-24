// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `OccupiedEntry::into_mut` used to be refused here by name: the entry's
// block-and-key pair is not a borrow of the table, so a `remove` between the
// `entry` call and the read would have left `busty_btree_get` answering NULL.
// The slot read is answered now, and a key the table lost ends at a loud abort
// in the runtime rather than a null dereference; the entry is consumed as a
// move so its probe key is given back once and never freed by its binding.
// The program is the shape serde_json's `Entry::or_insert` needs.
// ---
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<i64, i64> = BTreeMap::new();
    map.insert(1, 10);
    match map.entry(1) {
        Entry::Occupied(occupied) => {
            let slot = occupied.into_mut();
            *slot = 99;
        }
        Entry::Vacant(vacant) => {
            vacant.insert(0);
        }
    }
    println!("{}", map.len());
}
