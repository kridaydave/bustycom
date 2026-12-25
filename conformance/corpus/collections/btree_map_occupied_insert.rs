// kind = "pass"
// stdout = "inserted\nreplaced one\nunexpected old\nstored new\nlen 1\nold new now three\nwrapped old three now four\nnumber old 8 now 10\nlen 1\n"
// exit = 0
// ---
// `OccupiedEntry::insert` replaces the value behind the entry and hands back
// the old one — serde_json's `map.rs:925` writes it as
// `Entry::Occupied(mut occupied) => Some(occupied.insert(v))`. The old value
// leaves the table owning its buffer and is released once by the caller, the
// new value takes the slot, and the entry's probe key is still the entry's to
// release when it goes.
use std::collections::btree_map::{Entry, OccupiedEntry};
use std::collections::BTreeMap;

struct Slot<'a> {
    occupied: OccupiedEntry<'a, String, String>,
}

impl<'a> Slot<'a> {
    fn insert(&mut self, value: String) -> String {
        self.occupied.insert(value)
    }
}

fn replace(map: &mut BTreeMap<String, String>, key: String, value: String) -> Option<String> {
    match map.entry(key) {
        Entry::Occupied(mut occupied) => Some(occupied.insert(value)),
        Entry::Vacant(vacant) => {
            vacant.insert(value);
            None
        }
    }
}

fn main() {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    match replace(&mut map, String::from("a"), String::from("one")) {
        Some(old) => println!("unexpected {}", old),
        None => println!("inserted"),
    }
    match replace(&mut map, String::from("a"), String::from("old")) {
        Some(old) => println!("replaced {}", old),
        None => println!("unexpected"),
    }
    match replace(&mut map, String::from("a"), String::from("new")) {
        Some(old) => println!("unexpected {}", old),
        None => println!("unexpected"),
    }
    match map.get(&String::from("a")) {
        Some(value) => println!("stored {}", value),
        None => println!("missing"),
    }
    println!("len {}", map.len());

    match map.entry(String::from("a")) {
        Entry::Occupied(mut o) => {
            let old = o.insert(String::from("three"));
            println!("old {} now {}", old, o.get());
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    match map.entry(String::from("a")) {
        Entry::Occupied(o) => {
            let mut slot = Slot { occupied: o };
            let old = slot.insert(String::from("four"));
            println!("wrapped old {} now {}", old, slot.occupied.get());
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    let mut n: BTreeMap<String, i64> = BTreeMap::new();
    n.insert(String::from("k"), 8);
    match n.entry(String::from("k")) {
        Entry::Occupied(mut o) => {
            let old = o.insert(9);
            let slot = o.into_mut();
            *slot = *slot + 1;
            println!("number old {} now {}", old, *slot);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    println!("len {}", n.len());
}
