// kind = "error"
// code = "E0432"
//
// An import through a module that does not exist: `E0432`, quoted at the longest
// prefix that resolved.
// ---
use crate::nope::f;

fn main() {
    println!("x");
}
