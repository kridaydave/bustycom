// kind = "refuse"
// code = "BUSTY002"
// stdout = "2 true\n"
// exit = 0
//
// The other half of `std_hashset`: an element type this build does not hash. The
// table hashes the element's own bytes — an integer, a `bool`, a `char`, a `&str`
// or a `String` — and a struct's bytes are its layout, padding included, so a
// table keyed by one would answer by whatever the padding happened to hold. rustc
// accepts this program (the derives give `Hash` and `Eq`), so the case demands a
// refusal by name, and the stdout is what rustc prints for the day the refusal is
// lifted.
// ---
use std::collections::HashSet;

#[derive(PartialEq, Eq, Hash)]
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let mut s: HashSet<Point> = HashSet::new();
    s.insert(Point { x: 1, y: 2 });
    s.insert(Point { x: 1, y: 1 });
    println!("{} {}", s.len(), s.contains(&Point { x: 1, y: 1 }));
}
