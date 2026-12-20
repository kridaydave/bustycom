// kind = "pass"
// stdout = "imported\n"
// exit = 0
//
// A unit variant a `use` put in scope is that variant in a tuple element, not a
// new binding: rustc reads the value namespace first. Bound as a name, the pair
// below matched every value and printed the arm for any two shapes.
// ---
#[derive(Clone, Copy)]
enum E {
    V,
    W,
}

use E::V;
use E::W;

fn main() {
    let (a, b) = (V, W);
    match (a, b) {
        (V, W) => println!("imported"),
        _ => println!("no"),
    }
}
