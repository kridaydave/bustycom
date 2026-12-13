// kind = "pass"
// stdout = "occupied\nvacant 6\n2\n"
// exit = 0
//
// `alloc::collections::btree_map::Entry` is the spelling serde_json imports
// (`use alloc::collections::btree_map::Entry as EntryImpl;`, `src/map.rs:289`), and
// it names the same enum the `std` module declares rather than a second one: the
// alloc mirror re-exports `Entry`, `VacantEntry` and `OccupiedEntry`, so the tag
// `busty-codegen` writes for `.entry()` is the same value whichever path the
// program spelled.
//
// The program is the shape `src/map.rs:1057` needs — a `match` on the entry, with
// `VacantEntry::insert` answering the slot it wrote — through the `alloc` path only,
// so a re-export that resolved as a name but not as a payload type would refuse
// here rather than pass.
// ---
extern crate alloc;
use alloc::collections::btree_map::Entry as EntryImpl;
use alloc::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<i64, i64> = BTreeMap::new();
    map.insert(1, 10);

    match map.entry(1) {
        EntryImpl::Occupied(_occupied) => println!("occupied"),
        EntryImpl::Vacant(vacant) => {
            vacant.insert(0);
        }
    }

    match map.entry(2) {
        EntryImpl::Vacant(vacant) => {
            let slot = vacant.insert(5);
            *slot = *slot + 1;
            println!("vacant {}", slot);
        }
        EntryImpl::Occupied(_occupied) => println!("occupied"),
    }

    println!("{}", map.len());
}
