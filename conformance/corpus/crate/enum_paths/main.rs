// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// An enum in another file, its variants reached both by a qualified path and by a name
// a `use` bound: the qualifier of a variant path is a path, not one segment.
// ---
mod shapes;

use crate::shapes::Color;

fn main() {
    let c = shapes::Color::Red;
    let d = Color::Green;
    println!("{}", pick(c) + pick(d));
}

fn pick(c: Color) -> i32 {
    match c {
        Color::Red => 1,
        Color::Green => 2,
    }
}
