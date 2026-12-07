// kind = "error"
// code = "E0603"
//
// A `pub use` of a private function: re-exporting may not widen what it re-exports,
// which rustc reports as the item's own privacy under `E0603`.
// ---
mod a;

pub use crate::a::hidden;

fn main() {
    println!("x");
}
