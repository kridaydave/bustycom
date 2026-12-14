// kind = "error"
// code = "E0594"
//
// A write through a pointer that shares its block. A field store through `arc`
// needs the pointer's `DerefMut`, and an `Arc` has none — rustc's E0594, not a
// store into shared data.
// ---
use std::sync::Arc;

struct Point {
    x: i64,
}

fn main() {
    let mut arc = Arc::new(Point { x: 1 });
    arc.x = 2;
    println!("{}", arc.x);
}
