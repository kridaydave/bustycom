// kind = "pass"
// stdout = "borrowed\ncloned\ndone\n"
// exit = 0
//
// Two shared borrows and a copy of one of them. `RefCell` carries rustc's borrow
// count and `borrow` raises it, so the second `try_borrow` answers `Ok` for the same
// reason rustc's does — a shared borrow may coexist with a shared borrow — and the
// guards give their count back at the end of the block. `guard.clone()` is declared
// as an inherent method, the copy rustc's `Clone` is: a copy of one reference whose
// end raises and lowers the count the same way.
//
// This case is the *legal* side; `refcell_counter` is the counter's refusals and
// `refcell_counter_violation` is the panic.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    match c.try_borrow() {
        Ok(_) => println!("borrowed"),
        Err(_) => println!("poisoned"),
    }
    let g = c.borrow();
    let h = g.clone();
    match c.try_borrow() {
        Ok(_) => println!("cloned"),
        Err(_) => println!("poisoned"),
    }
    let _ = h;
    let _ = g;
    println!("done");
}
