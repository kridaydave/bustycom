// kind = "pass"
// stdout = "held 1\n"
// exit = 101
//
// The violation rustc panics on is the one this build panics on: a `borrow_mut`
// while a shared guard is alive ends the process after the guard's own print, with
// rustc's exit status and nothing of its own printed. Answering the call instead —
// handing out a mutable borrow over a live shared one — would be a wrong program
// that runs, which is the failure this case exists to catch; refusing it at compile
// time would be a refusal rustc does not make, since the two borrows are two
// different cells to the borrow checker.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(1u8);
    let g = c.borrow();
    println!("held {}", *g);
    let m = c.borrow_mut();
    println!("never {}", *m);
}
