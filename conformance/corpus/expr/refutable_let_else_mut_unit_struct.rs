// kind = "error"
// code = "E0530"
//
// A `mut` head in a `let … else` is a binding outright, and a unit struct's name is
// not a binding's to take: rustc's `let bindings cannot shadow unit structs`. The
// `else` clause makes a refutable pattern legal, not a shadowed name.
// ---
struct U;

fn main() {
    let u = U;
    let mut U = u else { return; };
    println!("done");
}
