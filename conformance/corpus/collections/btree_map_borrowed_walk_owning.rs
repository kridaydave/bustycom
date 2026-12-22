// kind = "pass"
// stdout = "a alpha 1\nb beta 2\n3\n"
// exit = 0
// ---
// A borrowed walk over a map whose values hold their own text: `for (k, v) in &m`
// hands `&String` and `&Entry`, so nothing is taken out of the column and the
// release at the end of the scope is the table's own.
use std::collections::BTreeMap;

struct Entry {
    name: String,
    count: u32,
}

fn main() {
    let mut m: BTreeMap<String, Entry> = BTreeMap::new();
    m.insert(String::from("a"), Entry { name: String::from("alpha"), count: 1 });
    m.insert(String::from("b"), Entry { name: String::from("beta"), count: 2 });
    let mut total = 0u32;
    for (k, v) in &m {
        total = total + v.count;
        println!("{} {} {}", k, v.name, v.count);
    }
    println!("{}", total);
}
