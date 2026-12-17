// kind = "error"
// code = "E0308"
//
// An `impl Trait` return type is opaque: the caller may hold it and call the
// bounds it was written with, and may not name the type behind it. `squares()`
// answers `impl Iterator<Item = i32>`, so `let v: Vec<i32> = squares();` is
// rustc's E0308 — "expected `Vec<i32>`, found opaque type" — and `collect` is
// what rustc's help recommends. A build that resolves the opaque to its concrete
// type for every question answers "of course" and compiles this.
// ---
fn squares() -> impl Iterator<Item = i32> {
    (0..3).map(|v| v * v)
}

fn main() {
    let v: Vec<i32> = squares();
    println!("{:?}", v);
}
