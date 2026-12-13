// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
// phrase = "a `btree_map::OccupiedEntry` method this build does not implement (`into_mut`)"
//
// `OccupiedEntry::into_mut` answers a slot read out of an entry's `{ block, key }`
// pair, and that pair is not a borrow of the table. A `remove` between the `entry`
// call and the read leaves the block without the key, `busty_btree_get` answers NULL,
// and the read is a dereference of null — rustc refuses that program at checkout with
// E0499 because its entry borrows the map, which this build's entry does not.
//
// So the method is refused by name, with the cause in the sentence, until an entry
// can prove its slot. `VacantEntry::insert` and `or_insert` are answered: they write
// through the pair and then re-probe, which a stale slot cannot break.
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the method and never reaches them, which is what a `refuse` case records.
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
