// kind = "pass"
// stdout = "2 70\n"
// exit = 0
//
// `alloc::collections::BTreeMap` is the map `std::collections::BTreeMap` re-exports.
// The import is a `pub use` of the one table, so a crate written against `alloc` and a
// crate written against `std` share a type and a calling convention.
// ---
extern crate alloc;
use alloc::collections::BTreeMap;

fn main() {
    let mut calls: BTreeMap<i64, i64> = BTreeMap::new();
    calls.insert(7, 70);
    calls.insert(3, 30);
    println!("{} {}", calls.len(), *calls.get(&7).unwrap_or(&0));
}
