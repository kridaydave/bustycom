// kind = "pass"
// stdout = "2 true\n"
// exit = 0
//
// The other half of `std_hashset`, and it was a `refuse` case: an element type this
// build did not hash. The table hashes the element's own bytes, and a struct's bytes
// are its layout, padding included, so a table keyed by one would have answered by
// whatever the padding happened to hold.
//
// The refusal is lifted for a struct whose bytes *are* its value: `Point`'s two
// `i64`s fill its sixteen bytes exactly, so the size is the sum of its fields and
// there is no padding to answer from. Byte equality is then the derived equality,
// which is why the case passes. A key with padding is still refused by name — the
// reason has moved from "a struct" to "a struct with a byte no field named".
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
