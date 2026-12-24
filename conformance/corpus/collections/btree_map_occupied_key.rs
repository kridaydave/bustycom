// kind = "pass"
// stdout = "occupied b len 1\nvalue 21\nkey again b\nstored 21\nlen 1\n"
// exit = 0
// ---
// `OccupiedEntry::key` borrows the probe key the entry owns and leaves the
// entry alive: the reference reads that key through a wrapper field (the shape
// serde_json's `map.rs:823` writes), a later `into_mut` consumes the same
// entry, and an occupied entry dropped unused releases its key once.
use std::collections::btree_map::{Entry, OccupiedEntry};
use std::collections::BTreeMap;

struct Occupied<'a> {
    occupied: OccupiedEntry<'a, String, i64>,
}

impl<'a> Occupied<'a> {
    fn key(&self) -> &String {
        self.occupied.key()
    }
}

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    m.insert(String::from("b"), 20);

    match m.entry(String::from("b")) {
        Entry::Occupied(o) => {
            let k = o.key();
            println!("occupied {} len {}", k, k.len());
            let v = o.into_mut();
            *v = *v + 1;
            println!("value {}", v);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    match m.entry(String::from("b")) {
        Entry::Occupied(o) => {
            let w = Occupied { occupied: o };
            println!("key again {}", w.key());
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    {
        let _dropped = m.entry(String::from("b"));
    }
    match m.get(&String::from("b")) {
        Some(v) => println!("stored {}", v),
        None => println!("missing"),
    }
    println!("len {}", m.len());
}
