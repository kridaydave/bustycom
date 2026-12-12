// kind = "pass"
// stdout = "borrowed\ncloned\ndone\n"
// exit = 0
//
// `RefCell` exists and its **shared** borrow is checked by what this build can prove
// rather than by a run-time flag: `borrow_mut` is the only way to get a `&mut` out of
// a `&RefCell`, it is refused at its call, so no second borrower can exist and both
// `borrow` and `try_borrow` are sound without counting anything. `guard.clone()` is
// declared as an inherent method — a copy of one reference is still one borrow — and
// the guard's *value* is not readable here: `*g` is a place use through a `Deref`,
// refused by name (see `errors/guard_deref_refused`).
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
