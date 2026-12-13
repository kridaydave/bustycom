// kind = "pass"
// stdout = "3\na 101\nb 12\nc 4\n"
// exit = 0
//
// `btree_map::Entry` is a real enum here: `entry(k)` answers the variant the table
// decides, `VacantEntry::insert` writes in sorted position and answers the slot it
// owns, and `OccupiedEntry::into_mut` answers the slot that was already there.
//
// The discriminator is `busty_btree_contains`, so the tag is a fact about the table
// rather than a guess at the call site, and both payload slots are written by the
// same instruction sequence — a `match` on the enum reads a value either way.
//
// `or_insert` is unchanged beside it: it still re-probes with the key rather than
// trusting a slot index, because nothing in this build pins a slot across a write.
//
// The refusal this type used to be was not a pattern feature: `E::A(v)` on a plain
// enum compiles and prints here, so `Entry::Vacant(v)` failing was the scrutinee's
// type, not a missing pattern form.
// ---
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<String, i64> = BTreeMap::new();
    map.insert("a".to_string(), 1);

    // absent key: the vacant variant carries the entry, and `insert` writes it
    match map.entry("b".to_string()) {
        Entry::Vacant(vacant) => {
            let slot = vacant.insert(2);
            *slot = *slot + 10;
        }
        Entry::Occupied(occupied) => {
            println!("unexpected occupied {}", occupied.get());
        }
    }

    // present key: the occupied variant answers the slot without writing
    match map.entry("a".to_string()) {
        Entry::Vacant(vacant) => {
            vacant.insert(0);
        }
        Entry::Occupied(occupied) => {
            let slot = occupied.into_mut();
            *slot = *slot + 100;
        }
    }

    // and `or_insert` still answers the value's address
    let slot = map.entry("c".to_string()).or_insert(3);
    *slot = *slot + 1;

    println!("{}", map.len());
    match map.get("a") {
        Some(value) => println!("a {}", value),
        None => println!("a missing"),
    }
    match map.get("b") {
        Some(value) => println!("b {}", value),
        None => println!("b missing"),
    }
    match map.get("c") {
        Some(value) => println!("c {}", value),
        None => println!("c missing"),
    }
}
