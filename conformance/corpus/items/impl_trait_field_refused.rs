// kind = "error"
// code = "E0609"
//
// An `impl Trait` return type is opaque to its caller: the hidden struct's
// fields are the declaring body's business, and reading one is rustc's E0609.
// The value itself is still the caller's to hold and to compare.
// ---
#[derive(PartialEq)]
struct Point {
    x: i64,
}

fn make_point() -> impl PartialEq {
    Point { x: 3 }
}

fn main() {
    let p = make_point();
    println!("{}", p == make_point());
    println!("{}", p.x + 1);
}
