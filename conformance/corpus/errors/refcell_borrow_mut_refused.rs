// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// **`borrow_mut` is refused by name, never ignored.** A `&mut` out of a shared
// reference is the one promise this build's source bodies cannot keep — the same
// class of store as `Cell::set`, which the backend owns — and a `RefCell` that
// handed one out while checking nothing would let a shared and a mutable borrow
// alias: a wrong program that runs. The declaration names
// `__busty_refcell_borrow_mut`, which has no emission, so the program meets that
// name rather than a silent success.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let g = c.borrow_mut();
    let _ = g;
    println!("7");
}
