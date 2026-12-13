// `try_borrow_mut` is declared and not built, exactly as `borrow_mut` is, and the
// refusal names the method at the call: an `Err` would say the borrow is impossible
// right now, which is a run-time fact this build has no flag to know; what is true is
// that a `&mut` out of a shared reference is not something it hands out at all.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    match c.try_borrow_mut() {
        Ok(_) => println!("mut"),
        Err(_) => println!("err"),
    }
}
