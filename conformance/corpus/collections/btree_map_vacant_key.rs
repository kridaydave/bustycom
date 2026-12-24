// kind = "pass"
// stdout = "vacant a len 1\ninserted 11\noccupied 20\nlen 2\n"
// exit = 0
// ---
// `VacantEntry::key` borrows the probe key the entry owns: the reference reads
// that key before `insert` hands it to the table, and an entry bound to a local
// and dropped unused still releases its own key once.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    m.insert(String::from("b"), 20);

    match m.entry(String::from("a")) {
        Entry::Vacant(v) => {
            let k = v.key();
            println!("vacant {} len {}", k, k.len());
            let value = v.insert(10);
            *value = *value + 1;
            println!("inserted {}", value);
        }
        Entry::Occupied(_) => println!("unexpected"),
    }

    match m.entry(String::from("b")) {
        Entry::Occupied(o) => println!("occupied {}", o.get()),
        Entry::Vacant(_) => println!("unexpected"),
    }

    {
        let _dropped = m.entry(String::from("z"));
    }
    println!("len {}", m.len());
}
