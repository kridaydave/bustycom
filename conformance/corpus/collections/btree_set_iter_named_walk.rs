// kind = "pass"
// stdout = "2\n5\n9\n...\n"
// exit = 0
// notes = "`BTreeSet::iter` named as `btree_set::Iter<T>` answers the walked cursor rather than the borrow, and stepping it reads the set in key order."
// ---
//
// `alloc::collections::btree_set` is the module a crate names the set's borrowed
// walk by, and rustc's `BTreeSet::iter` answers that struct — not a borrow of the
// set. So a signature that writes `btree_set::Iter<u8>` is asking for a cursor:
// this build answers one whenever the position names the type, and keeps the
// borrow a `for` loop walks in every other position. The three prints are the two
// keys in order and then the end of the range, and the fourth is the `for` loop
// over the same set, which must still bind the elements and not the cursor.
use std::collections::btree_set;
use std::collections::BTreeSet;

fn walk(set: &BTreeSet<u8>) -> btree_set::Iter<u8> {
    set.iter()
}

fn main() {
    let mut set: BTreeSet<u8> = BTreeSet::new();
    set.insert(9);
    set.insert(2);
    set.insert(5);
    let mut cursor = walk(&set);
    match cursor.next() {
        Some(value) => println!("{}", *value),
        None => println!("none"),
    }
    match cursor.next() {
        Some(value) => println!("{}", *value),
        None => println!("none"),
    }
    match cursor.next() {
        Some(value) => println!("{}", *value),
        None => println!("none"),
    }
    let mut order = String::new();
    for value in &set {
        order.push_str(".");
        let _ = value;
    }
    println!("{order}");
}
