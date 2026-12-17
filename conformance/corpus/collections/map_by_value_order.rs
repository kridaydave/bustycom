// kind = "pass"
// stdout = "a 1\nb 2\nc 3\n"
// exit = 0
//
// `for (k, v) in map` — rustc's `IntoIterator for BTreeMap<K, V>`, every entry
// moved out of the table in key order. The keys are `String`s inserted out of
// order, so this pins two things at once: the walk is the table's key order and
// not its storage order, and each key's buffer leaves the table for the binding
// exactly once — the entry's slot is emptied as the walk passes, so the table's
// own release has nothing left to free (valgrind: no leak, no invalid free).
// ---
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, i64> = BTreeMap::new();
    m.insert(String::from("c"), 3);
    m.insert(String::from("a"), 1);
    m.insert(String::from("b"), 2);
    for (k, v) in m {
        println!("{} {}", k, v);
    }
}
