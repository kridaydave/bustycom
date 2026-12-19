// kind = "refuse"
// code = "BUSTY002"
// phrase = "whose head binds one name over"
// stdout = "11\n22\n"
// exit = 0
//
// A map's entry bound to *one* name: `for e in map.iter()` is `e: (&K, &V)` in rustc,
// and this build has no pair value to hand the walk — it reads the key and the value
// side by side instead. Refused by name, and the sentence names the head, because the
// head is what the walk cannot answer.
//
// The row exists for the sentence. This program used to refuse with "a `for` loop over
// `&BTreeMap` … is not implemented in this build" — the same words a wildcard pair head
// drew, where one of the two compiles and this one does not. A refusal that names the
// wrong mechanism sends the next reader after a surface that is already there, so the
// repair was to narrow the shape (the pair head with `_` now runs,
// `collections/btree_iter_wildcard_over_the_entry.rs`) and to say what is left.
// ---
use std::collections::BTreeMap;

fn main() {
    let mut map: BTreeMap<u32, u32> = BTreeMap::new();
    map.insert(1, 10);
    map.insert(2, 20);
    for e in map.iter() {
        println!("{}", e.0 + e.1);
    }
}
