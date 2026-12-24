// The entry API over a `BTreeMap` whose keys and values own buffers:
// `entry`, `or_insert`, `or_insert_with`, `OccupiedEntry::get/get_mut/into_mut`
// and `VacantEntry::insert`. An occupied `or_insert` gives back both arguments
// it was offered, a value inserted is owned by the table alone, and the lazy
// default runs only on a vacant key.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    map.insert(String::from("a"), String::from("one"));

    let slot = map.entry(String::from("a")).or_insert(String::from("two"));
    println!("occupied {}", slot);

    let e = map.entry(String::from("b"));
    let slot = e.or_insert(String::from("three"));
    println!("vacant {}", slot);

    let slot = map.entry(String::from("a")).or_insert_with(|| {
        println!("called");
        String::from("NOPE")
    });
    println!("lazy occupied {}", slot);

    let slot = map.entry(String::from("c")).or_insert_with(|| String::from("four"));
    println!("lazy vacant {}", slot);

    match map.entry(String::from("a")) {
        Entry::Occupied(mut o) => {
            let mut value = o.get_mut();
            value.push_str("!");
            println!("get_mut {}", o.get());
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    match map.entry(String::from("b")) {
        Entry::Vacant(v) => {
            let value = v.insert(String::from("x"));
            println!("inserted {}", value);
        }
        Entry::Occupied(_) => println!("unexpected"),
    }

    let mut n: BTreeMap<String, i64> = BTreeMap::new();
    n.insert(String::from("k"), 40);
    match n.entry(String::from("k")) {
        Entry::Occupied(o) => {
            let v = o.into_mut();
            *v = *v + 2;
            println!("into {}", *v);
        }
        Entry::Vacant(_) => println!("unexpected"),
    }
    let _unused = map.entry(String::from("z"));
    println!("len {}", map.len());
}
