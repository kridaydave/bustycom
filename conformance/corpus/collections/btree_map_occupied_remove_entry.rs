// kind = "pass"
// stdout = "got a one\nlen 2\nwrapped b two\nkept three\nlen 2\nnum k 9\nn len 0\n"
// exit = 0
// ---
// `OccupiedEntry::remove_entry` is `remove`'s removal answering the key the
// table kept beside the value — serde_json's `map.rs:1021` writes it as
// `Entry::Occupied(occupied) => self.occupied.remove_entry()`. The pair leaves
// owning both buffers: the table's key moves into the caller's tuple rather than
// being released with the slot, the value leaves the slot, the entry's probe key
// is released once, and the table is usable afterwards.
use std::collections::btree_map::{Entry, OccupiedEntry};
use std::collections::BTreeMap;

struct Slot<'a> {
    occupied: OccupiedEntry<'a, String, String>,
}

impl<'a> Slot<'a> {
    fn remove_entry(self) -> (String, String) {
        self.occupied.remove_entry()
    }
}

fn main() {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    map.insert(String::from("a"), String::from("one"));
    map.insert(String::from("b"), String::from("two"));
    map.insert(String::from("c"), String::from("three"));
    match map.entry(String::from("a")) {
        Entry::Occupied(o) => {
            let (k, v) = o.remove_entry();
            println!("got {} {}", k, v);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    println!("len {}", map.len());
    match map.entry(String::from("b")) {
        Entry::Occupied(o) => {
            let slot = Slot { occupied: o };
            let (k, v) = slot.remove_entry();
            println!("wrapped {} {}", k, v);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    match map.get(&String::from("c")) {
        Some(v) => println!("kept {}", v),
        None => println!("lost"),
    }
    map.insert(String::from("d"), String::from("four"));
    println!("len {}", map.len());
    let mut n: BTreeMap<String, i64> = BTreeMap::new();
    n.insert(String::from("k"), 8);
    match n.entry(String::from("k")) {
        Entry::Occupied(o) => {
            let (k, v) = o.remove_entry();
            println!("num {} {}", k, v + 1);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    println!("n len {}", n.len());
}
