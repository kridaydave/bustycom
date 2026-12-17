// kind = "pass"
// stdout = "[1, 2]\n"
// exit = 0
//
// `Vec::clone(&inner)` where `inner` is an `Rc<Vec<i64>>`: rustc coerces the
// argument's `&Rc<Vec<i64>>` down to `&Vec<i64>` through `Rc`'s `Deref` and
// clones the vector. #1299 pinned the gap by name — this build reported the
// `Deref` between the argument and the container as a type error on a program
// rustc compiles — and the walk is there now, so the case is promoted in place
// rather than deleted: what it pins is still the coercion, only the answer
// changed.
// ---
use std::rc::Rc;

fn main() {
    let inner = Rc::new(vec![1i64, 2]);
    let copy = Vec::clone(&inner);
    println!("{:?}", copy);
}
