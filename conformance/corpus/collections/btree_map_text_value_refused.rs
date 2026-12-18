// kind = "refuse"
// code = "BUSTY002"
// phrase = "a `BTreeMap` of `String` values"
// stdout = "1\n"
// exit = 0
// ---
// A `String` value owns a buffer, and the map's free walks its table's blocks and
// nothing inside them, so accepting this shape leaks one buffer per entry alive at
// drop: measured before the gate widened, this program printed `1` and valgrind
// reported `definitely lost: 1 bytes in 1 blocks`.
//
// The gate that was meant to stop it asked its question of `Ty::Adt` values only,
// and a builtin `String` is `Ty::String`: not an `Adt`, so never asked. The value
// is refused by name now, at the constructor, with the sentence a struct holding a
// `String` already got.

use std::collections::BTreeMap;

fn main() {
    let mut m: BTreeMap<&str, String> = BTreeMap::new();
    m.insert("k", String::from("v"));
    println!("{}", m.len());
}
