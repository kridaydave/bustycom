// kind = "pass"
// stdout = "5 2\n"
// exit = 0
//
// The shared guard of a `RefCell`, and a field read off a guard that is a
// *temporary*: `cell.borrow().top` is a field of a value the statement owns, and
// the field is read through the guard's word rather than copied out of the guard —
// a copy of the whole pointee would be a second owner of what the cell holds.
// ---
use std::cell::RefCell;

struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let cell = RefCell::new(Point { x: 5, y: 2 });
    println!("{} {}", cell.borrow().x, cell.borrow().y);
}
