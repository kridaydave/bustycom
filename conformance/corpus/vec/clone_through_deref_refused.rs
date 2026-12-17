// kind = "pass"
// stdout = "[1, 2]\n"
// exit = 0
//
// `Vec::clone(&inner)` where `inner` is an `Rc<Vec<i64>>`: rustc coerces the
// argument's `&Rc<Vec<i64>>` down to `&Vec<i64>` through `Rc`'s `Deref` and
// clones the vector.
//
// The deref-coercion-at-an-argument wall this case was filed as is gone —
// #1299 made a container's `clone` resolve through the type's own name, and the
// call now prints rustc's `[1, 2]`. The case keeps its path and its name, as a
// refusal the compiler outgrew does: the scoreboard counts it by name, and a
// rename would read as a loss.
// ---
use std::rc::Rc;

fn main() {
    let inner = Rc::new(vec![1i64, 2]);
    let copy = Vec::clone(&inner);
    println!("{:?}", copy);
}
