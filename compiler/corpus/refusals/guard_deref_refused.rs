// A guard's value is read through its `Deref`, and a `Deref` here is a place use
// through a user impl, which this build does not lower. The refusal names the guard
// rather than reporting a type with no target: rustc's `Ref` *does* have one, so
// `cannot be dereferenced` would be a false sentence about the program.
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(7i32);
    let g = c.borrow();
    println!("{}", *g);
}
