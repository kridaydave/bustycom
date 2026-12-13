// kind = "refuse"
// code = "BUSTY002"
// stdout = "2 true\n"
// exit = 0
//
// The other half of `std_btreeset`: a key type this build does not order. The
// table compares keys by their bytes, with the sign bit flipped for a signed
// integer and by content for text — an integer, a `bool`, a `char`, a `&str` or
// a `String`. A struct key has no byte order this build can derive, so the
// order would be whatever the struct's layout happened to be and a program
// would iterate wrongly rather than not at all. rustc accepts this program
// (the derive gives `Ord`), so the case demands a refusal by name, and the
// stdout is what rustc prints for the day the refusal is lifted.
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
