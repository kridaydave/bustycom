// kind = "pass"
// stdout = "2 true\n"
// exit = 0
//
// The other half of `std_btreeset`, and it was a `refuse` case: a key type this
// build did not order. The table compared keys by their bytes — with the sign bit
// flipped for a signed integer and by content for text — and a struct key has no
// byte order that is its value's, so the order would have been whatever the
// struct's layout happened to be and a program would have iterated wrongly rather
// than not at all.
//
// The refusal is lifted, and the reason is that the table no longer reads the key's
// bytes at all: `#[derive(Ord)]` writes `busty_key_cmp` — the type's own ordering
// operators, the walk `Ord::cmp` makes — and the table is created with that
// method's address and calls it on both operands of every comparison. A key whose
// order was written by hand still writes no comparator, and is refused by name.
// ---
use std::collections::BTreeSet;

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let mut s: BTreeSet<Point> = BTreeSet::new();
    s.insert(Point { x: 1, y: 2 });
    s.insert(Point { x: 1, y: 1 });
    println!("{} {}", s.len(), s.contains(&Point { x: 1, y: 1 }));
}
