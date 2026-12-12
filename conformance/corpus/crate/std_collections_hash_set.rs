// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// `std::collections` ships with `HashMap`, `Entry`, `BTreeMap` and `BTreeEntry`;
// `HashSet` is not among them. The refusal names the item and the module it is
// missing from, which is what tells the next crate which container to build.
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it, which is what a `refuse` case records.
// ---
use std::collections::HashSet;

fn main() {
    let mut seen = HashSet::new();
    seen.insert(1i32);
    println!("{}", seen.len());
}
