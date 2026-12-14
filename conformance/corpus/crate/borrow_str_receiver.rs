// kind = "pass"
// stdout = "hi\n7\n"
// exit = 0
//
// The two impls a `Borrow` call can land on, at the positions serde_json's
// `Map::get<Q>` bound `String: Borrow<Q>` names. `String::borrow` has two
// answers — `impl Borrow<str> for String` and the blanket
// `impl<T> Borrow<T> for T` — and the written type `&str` is what picks the
// first; `u64::borrow` has only the blanket one. Before this unit the first call
// was a missing name and the second was E0599, because a blanket impl's method
// was never a candidate for a concrete receiver.
// ---
use std::borrow::Borrow;

fn main() {
    let s = String::from("hi");
    let view: &str = s.borrow();
    println!("{}", view);
    let n = 7u64;
    let r: &u64 = n.borrow();
    println!("{}", r);
}
