// kind = "error"
// code = "E0282"
//
// A `BTreeMap::new()` whose key and value nothing constrains is rustc's E0282, and
// the refusal names the table's own line. `len()` is a use but not a constraint: it
// reads the length, not the arguments, so it leaves them open.
//
// The failure this guards is a constructor that settles at the first thing it
// meets — a `len()` read as agreement, or a default key invented for a table
// nothing wrote. Either would compile this program and print `0`, where rustc
// refuses it.
// ---
use std::collections::BTreeMap;

fn main() {
    let versions = BTreeMap::new();
    println!("{}", versions.len());
}
