// kind = "pass"
// stdout = "1 3\n1 3\n"
// exit = 0
// ---
// `for (k, v) in map` over values that own a buffer. The owning walk takes each
// entry out of the table for the binding, and the table's own drop runs after it —
// so this row is the one that would free a buffer twice if the walk left the slot
// it emptied filled: the copy-out and the release would both free it.
use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    m.insert(String::from("a"), String::from("one"));
    m.insert(String::from("b"), String::from("two"));
    for (k, v) in m {
        println!("{} {}", k.len(), v.len());
    }
}
