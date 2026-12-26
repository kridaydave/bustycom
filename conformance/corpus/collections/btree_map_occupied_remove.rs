// kind = "pass"
// stdout = "took one\nlen 1\ngone\nkept two\nabsent\nkey is c\nwrote three!\nlen 3\nwrapped two\nlast len 2\nnumber 9\nnumbers 2 12\n"
// exit = 0
// ---
// `OccupiedEntry::remove` takes the value out of the table and leaves the
// entry consumed — serde_json's `map.rs:958` writes it as
// `Entry::Occupied(occupied) => self.occupied.remove()`, through its own
// wrapper struct. The returned value survives the removal and is released once
// by the caller, the slot it left is not read again, the table's key is
// released with the slot and the entry's probe key exactly once, and the table
// is usable afterwards: a missing key still answers `None`, a key goes back in
// and the length tracks both.
use std::collections::btree_map::{Entry, OccupiedEntry};
use std::collections::BTreeMap;

struct Slot<'a> {
    occupied: OccupiedEntry<'a, String, String>,
}

impl<'a> Slot<'a> {
    fn remove(self) -> String {
        self.occupied.remove()
    }
}

fn take(map: &mut BTreeMap<String, String>, key: String) -> Option<String> {
    match map.entry(key) {
        Entry::Occupied(occupied) => Some(occupied.remove()),
        Entry::Vacant(vacant) => {
            vacant.insert(String::from("fresh"));
            None
        }
    }
}

fn main() {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    map.insert(String::from("a"), String::from("one"));
    map.insert(String::from("b"), String::from("two"));
    match take(&mut map, String::from("a")) {
        Some(value) => println!("took {}", value),
        None => println!("missed"),
    }
    println!("len {}", map.len());
    match map.get(&String::from("a")) {
        Some(value) => println!("still {}", value),
        None => println!("gone"),
    }
    match map.get(&String::from("b")) {
        Some(value) => println!("kept {}", value),
        None => println!("lost"),
    }
    match take(&mut map, String::from("a")) {
        Some(value) => println!("again {}", value),
        None => println!("absent"),
    }
    match map.entry(String::from("c")) {
        Entry::Occupied(occupied) => {
            println!("unexpected {}", occupied.remove());
        }
        Entry::Vacant(vacant) => {
            println!("key is {}", vacant.key());
            let value = vacant.insert(String::from("three"));
            value.push_str("!");
            println!("wrote {}", value);
        }
    }
    println!("len {}", map.len());

    match map.entry(String::from("b")) {
        Entry::Occupied(occupied) => {
            let slot = Slot { occupied };
            println!("wrapped {}", slot.remove());
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    println!("last len {}", map.len());

    let mut n: BTreeMap<String, i64> = BTreeMap::new();
    n.insert(String::from("k"), 8);
    n.insert(String::from("m"), 10);
    match n.entry(String::from("k")) {
        Entry::Occupied(occupied) => {
            let taken = occupied.remove();
            println!("number {}", taken + 1);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    n.insert(String::from("z"), 12);
    println!("numbers {} {}", n.len(), n.get(&String::from("z")).copied().unwrap_or(-1));
}
