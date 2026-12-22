// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// A map whose value holds a `String`: the release runs the struct's glue over the
// table's value column, so the text goes back where the table does. Measured as a
// leak before that glue existed — `7 allocs, 5 frees`, `definitely lost: 7 bytes in
// 2 blocks` — and now clean under valgrind on both backends.
//
// `HashMap` still carries the refusal this row used to pin, so the pair is no longer
// one sentence for both tables: `hash_map_text_value_refused` holds the `HashMap`
// half and this row holds the `BTreeMap` half.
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
