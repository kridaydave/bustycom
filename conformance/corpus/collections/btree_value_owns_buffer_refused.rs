// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `BTreeMap` of `S` values"
// stdout = "1\n"
// exit = 0
// ---
// A map whose value holds a `String`: the map's release walks its table's blocks
// and nothing inside them, so the value's text would never go back — one lost
// buffer per entry alive at drop (valgrind: `7 allocs, 5 frees`, `definitely lost:
// 7 bytes in 2 blocks`). The value that holds a `Vec` was already refused by this
// sentence; the value that holds a `String` is the same question and joins it now
// that the struct's own release frees one.
//
// `HashMap` carries the same sentence from the same walk, so one case pins both.

use std::collections::BTreeMap;

struct S {
    name: String,
}

fn main() {
    let mut m: BTreeMap<String, S> = BTreeMap::new();
    m.insert(String::from("k"), S { name: String::from("mapval") });
    println!("{}", m.len());
}
