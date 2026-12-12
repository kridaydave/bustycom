// kind = "pass"
// stdout = "borrowed\ndone\n"
// exit = 0
//
// `RefCell` exists and its **shared** borrow is checked by what this build can prove
// rather than by a run-time flag: `borrow_mut` is the only way to get a `&mut` out of
// a `&RefCell`, it is declared and not built, so no second borrow can exist and both
// `borrow` and `try_borrow` are sound without counting anything. The guard's *use* —
// `*g` — is a place use through a user `Deref`, which this build does not lower, so
// what this case pins is the type, the constructor and the two shared borrowers.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    match c.try_borrow() {
        Ok(_) => println!("borrowed"),
        Err(_) => println!("poisoned"),
    }
    let g = c.borrow();
    let h = c.borrow();
    let _ = h;
    let _ = g;
    println!("done");
}
