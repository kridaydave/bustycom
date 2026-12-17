// kind = "pass"
// stdout = "[1, 2]\n"
// exit = 0
//
// `Vec::clone(&inner)` where `inner` is an `Rc<Vec<i64>>`: rustc coerces the
// argument's `&Rc<Vec<i64>>` down to `&Vec<i64>` through `Rc`'s `Deref` and
// clones the vector. This was refused by name — "no deref coercion at a call
// argument" — until #1299 resolved a container's `clone` through the type's own
// name, which is the same argument reached through `Rc`'s `deref` call. The row
// is promoted in place: the path, the program and rustc's answer are unchanged,
// and `compiler/corpus/promotions.tsv` records the promotion so the writer
// raises `min_passed`.
// ---
use std::rc::Rc;

fn main() {
    let inner = Rc::new(vec![1i64, 2]);
    let copy = Vec::clone(&inner);
    println!("{:?}", copy);
}
