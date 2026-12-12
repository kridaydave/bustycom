// `into_inner` moves the value out of the cell. rustc's borrow checker is what
// refuses an `into_inner` while a guard is alive; this build checks no lifetimes, so
// the move would take the value out from under a live guard. Declared, refused by
// name at the call.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let v = c.into_inner();
    println!("{}", v);
}
