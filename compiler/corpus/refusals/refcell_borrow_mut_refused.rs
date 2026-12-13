// `borrow_mut` is declared and not built, and the refusal names the **method the
// program wrote** at the call: a `&mut` out of a shared reference is the one store
// only the backend can hand out, so the checker refuses the call rather than
// compiling a mutable borrow nothing checked.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let g = c.borrow_mut();
    let _ = g;
    println!("7");
}
