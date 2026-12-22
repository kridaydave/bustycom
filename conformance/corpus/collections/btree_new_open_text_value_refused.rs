// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// The open path: `BTreeMap::new()` with nothing to expect, settled by the first
// insert. A fresh map's arguments are open variables the constructor never sees, so
// the bounds are asked where the body ends (`check_open_maps`) — and a value that
// owns a buffer needs no refusal there any more, only the glue the release runs.
// ---
// The open path: `BTreeMap::new()` with nothing to expect, settled by the first
// insert. Since a fresh map's arguments became open variables the constructor never
// sees the value, so the bounds are re-asked where the body ends (`check_open_maps`).
//
// Measured with the guard asking only about `Ty::Adt`, on the tree this case lands
// against: this program printed `1` and valgrind reported `definitely lost: 1 bytes
// in 1 blocks`, so the open path reached codegen with the leak the annotated path
// already had.

use std::collections::BTreeMap;

fn main() {
    let mut m = BTreeMap::new();
    m.insert("k", String::from("v"));
    println!("{}", m.len());
}
