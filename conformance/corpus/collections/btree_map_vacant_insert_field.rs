// kind = "pass"
// stdout = "inserted 6\nlen 1\nvalue 6\n"
// exit = 0
// ---
// `insert(self)` on a vacant entry held in a wrapper's field — serde_json's
// `map.rs:797` `self.vacant.insert(value)` — moves the entry out of the wrapper
// and cuts the field, so the wrapper's release cannot free the key the table
// now owns.
use std::collections::btree_map::{Entry, VacantEntry};
use std::collections::BTreeMap;

struct Booked<'a> {
    vacant: VacantEntry<'a, String, i64>,
}

impl<'a> Booked<'a> {
    fn insert(self, value: i64) -> &'a mut i64 {
        self.vacant.insert(value)
    }
}

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    match m.entry(String::from("a")) {
        Entry::Vacant(v) => {
            let b = Booked { vacant: v };
            let slot = b.insert(5);
            *slot = *slot + 1;
            println!("inserted {}", slot);
        }
        Entry::Occupied(_) => println!("unexpected"),
    }
    println!("len {}", m.len());
    match m.get(&String::from("a")) {
        Some(v) => println!("value {}", v),
        None => println!("missing"),
    }
}
