// kind = "pass"
// stdout = "first\ninserted two\nlazy occupied first\nlazy called c\nlazy vacant three\nget_mut first!\ninserted four\nlen 4\n"
// exit = 0
// ---
// The entry API over a table whose keys and values own buffers: an
// `or_insert` on an existing key releases the key and value it was offered,
// an entry bound to a local is consumed so its probe key is not freed a second
// time, `or_insert_with`'s closure runs only on the absent key, and
// `VacantEntry::insert` hands its key to the table rather than keeping one.
// An entry dropped without being used still gives its key buffer back.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("a"), String::from("first"));

    let held = m.entry(String::from("a")).or_insert(String::from("second"));
    println!("{}", held);

    let entry = m.entry(String::from("b"));
    let filled = entry.or_insert(String::from("two"));
    println!("inserted {}", filled);

    let same = m.entry(String::from("a")).or_insert_with(|| {
        println!("lazy called a");
        String::from("NOPE")
    });
    println!("lazy occupied {}", same);

    let fresh = m.entry(String::from("c")).or_insert_with(|| {
        println!("lazy called c");
        String::from("three")
    });
    println!("lazy vacant {}", fresh);

    match m.entry(String::from("a")) {
        Entry::Occupied(mut o) => {
            let mut value = o.get_mut();
            value.push_str("!");
            println!("get_mut {}", o.get());
        }
        Entry::Vacant(_) => println!("unexpected"),
    }

    match m.entry(String::from("d")) {
        Entry::Vacant(v) => {
            let value = v.insert(String::from("four"));
            println!("inserted {}", value);
        }
        Entry::Occupied(_) => println!("unexpected"),
    }

    let _left = m.entry(String::from("z"));
    println!("len {}", m.len());
}
