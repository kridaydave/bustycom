// kind = "error"
// code = "E0308"
//
// `&mut other` over a shared reference: the pattern asks for a mutable reference
// and the scrutinee is not one. rustc's `E0308` is the mismatch this pins, and the
// failure it guards is a pattern that took the `mut` for the binding's own and bound
// through the shared borrow.
// ---
fn main() {
    let n = 5i32;
    let r = &n;
    match r {
        &mut other => println!("{}", other),
    }
}
