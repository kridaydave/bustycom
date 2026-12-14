// kind = "pass"
// stdout = "8\n"
// exit = 0
//
// A `&mut` out of a shared reference, which only the backend can hand out, and the
// reason `RefCell` carries a count: `borrow_mut` stores −1 in the cell's borrow
// field, the guard reads the value through the cell's own address, and the count
// comes back to zero when the guard's binding ends. The case was a refusal at this
// path ("a call to `RefCell::borrow_mut` (…) is not implemented in this build") and
// it stays here as the promotion that pins the write: a `RefCell` that handed out a
// `&mut` while checking nothing would let a shared and a mutable borrow alias, and
// this is the program that would print the aliased value if it did.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let mut g = c.borrow_mut();
    *g = 8i32;
    println!("{}", *g);
}
