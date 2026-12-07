// kind = "error"
// code = "E0761"
//
// A module with both `a.rs` and `a/mod.rs` beside it: `E0761`. Guessing one would
// compile a file the other compiler never read.
// ---
mod a;

fn main() {
    println!("x");
}
