// kind = "pass"
// stdout = "-2147483648 -256 -2 -1 0 3 256 2147483647 \ntrue false 8\n-4294967296 -1 1 256 4294967296 \n-4294967297 -1 1 4294967296 \n"
// exit = 0
//
// A **signed** key in the sorted table: the signed arm is the same walk as the
// unsigned one with the sign bit flipped on the top byte, and nothing in the
// corpus crossed a byte on a signed key. `btree_unsigned_key_order.rs` pins every
// unsigned width and `set_by_value_order.rs` uses only `i64` values below 256, so
// the signed flag could have been dropped by `key_shape` and every case would
// still have been green.
//
// The `i32` map puts `i32::MIN`, a negative above a byte, `-1`, `0` and both ends
// of the range in one iteration, then asks whether a key that was never inserted
// (`-255`) is present: a lookup and an iteration disagreeing about the order would
// show as a wrong `contains_key` on a key between two stored ones. The `isize` set
// is the same order at machine width, and the `i64` map is a negative below
// `-2**32` beside a positive above it.
// ---
use std::collections::{BTreeMap, BTreeSet};

fn main() {
    let mut m: BTreeMap<i32, &str> = BTreeMap::new();
    for k in [3i32, -1, 256, -256, 0, -2147483648, 2147483647, -2] {
        m.insert(k, "k");
    }
    for (k, v) in m.iter() {
        let _ = v;
        print!("{} ", k);
    }
    println!("");
    println!("{} {} {}", m.contains_key(&-256), m.contains_key(&-255), m.len());

    let mut set: BTreeSet<isize> = BTreeSet::new();
    for k in [4294967296isize, -4294967296, 1, -1, 256] {
        set.insert(k);
    }
    for v in &set {
        print!("{} ", v);
    }
    println!("");

    let mut wide: BTreeMap<i64, u8> = BTreeMap::new();
    for k in [-4294967297i64, 4294967296, -1, 1] {
        wide.insert(k, 1);
    }
    for (k, v) in wide.iter() {
        let _ = v;
        print!("{} ", k);
    }
    println!("");
}
