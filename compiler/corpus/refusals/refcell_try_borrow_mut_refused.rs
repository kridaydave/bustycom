// `try_borrow_mut` is declared and not built, exactly as `borrow_mut` is: the
// `&mut` it promises is the promise this build cannot keep, and the diagnosis names
// `__busty_refcell_try_borrow_mut` rather than answering with an `Err` that would
// make a mutable borrow look impossible at run time while it is impossible only
// because nothing implements it.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    match c.try_borrow_mut() {
        Ok(_) => println!("mut"),
        Err(_) => println!("err"),
    }
}
