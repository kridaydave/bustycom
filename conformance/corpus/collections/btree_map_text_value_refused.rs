// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// A `String` value: the table's release runs the value's own glue over its column,
// as a vector's release runs its elements', so the buffer goes back where the table
// does. Refused by name before that glue existed — this program printed `1` with
// `definitely lost: 1 bytes in 1 blocks` — and the sentence it carried was the
// reason the row was worth keeping: `a value that owns a buffer needs element glue
// this build does not have`. The glue is here now, and this row is the leak
// measurement promoted in place.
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
