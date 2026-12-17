// kind = "refuse"
// code = "BUSTY002"
// stdout = "[1, 2]\n"
// exit = 0
//
// `Vec::clone(&inner)` where `inner` is an `Rc<Vec<i64>>`: rustc coerces the
// argument's `&Rc<Vec<i64>>` down to `&Vec<i64>` through `Rc`'s `Deref` and
// clones the vector. This build has no deref coercion at a call argument, so
// the `Deref` between the argument and the container is refused by name rather
// than reported as a type error against a program rustc compiles.
// ---
use std::rc::Rc;

fn main() {
    let inner = Rc::new(vec![1i64, 2]);
    let copy = Vec::clone(&inner);
    println!("{:?}", copy);
}
