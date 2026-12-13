// kind = "pass"
// stdout = "2\nvacant 11\npresent\n16\n8\n"
// exit = 0
//
// `btree_map::Entry` is a real enum here: `entry(k)` answers the variant the table
// decides — the discriminator is `busty_btree_contains`, so the tag is a fact about
// the table rather than a guess at the call site — and `VacantEntry::insert` writes
// in sorted position and answers the slot it owns.
//
// `or_insert` is the row that matters beside the new type: on an **absent** key it
// writes the argument, and on a **present** key it answers the value already stored
// and leaves it alone. The second half is the one a missing-key case cannot see:
// this table's `insert` replaces a stored value, so `or_insert` goes through
// `busty_btree_insert_absent` and the present-key line reads `16`, not `100`.
//
// The refusal this type used to be was never a pattern feature: `E::A(v)` on a plain
// enum compiles and prints in this build, so `Entry::Vacant(v)` failing was the
// scrutinee's type, not a missing pattern form.
// ---
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<String, i64> = BTreeMap::new();
    map.insert("a".to_string(), 1);

    match map.entry("a".to_string()) {
        Entry::Occupied(_occupied) => println!("present"),
        Entry::Vacant(vacant) => {
            vacant.insert(0);
        }
    }

    match map.entry("b".to_string()) {
        Entry::Vacant(vacant) => {
            let slot = vacant.insert(10);
            *slot = *slot + 1;
            println!("vacant {}", slot);
        }
        Entry::Occupied(_occupied) => println!("present"),
    }

    let present = map.entry("a".to_string()).or_insert(99);
    *present = *present + 15;
    println!("{}", present);

    let absent = map.entry("c".to_string()).or_insert(7);
    *absent = *absent + 1;
    println!("{}", absent);

    println!("{}", map.len());
}
