// kind = "refuse"
// code = "BUSTY002"
// stdout = "8\n"
// exit = 0
//
// **`borrow_mut` is refused by name, never ignored, and the name is the method's.**
// A `&mut` out of a shared reference is the one promise this build's source bodies
// cannot keep — the same class of store as `Cell::set`, which the backend owns — and
// a `RefCell` that handed one out while checking nothing would let a shared and a
// mutable borrow alias: a wrong program that runs. The diagnostic a program meets is
// *"a call to `RefCell::borrow_mut` (…) is not implemented in this build"*, at the
// call, rather than a diagnostic about an intrinsic in the prelude.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let mut g = c.borrow_mut();
    *g = 8i32;
    println!("8");
}
