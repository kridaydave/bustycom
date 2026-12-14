// kind = "pass"
// stdout = "x 10 y 2\nagain 2\n"
// exit = 0
//
// A field read and a field write through `RefCell`'s `RefMut` guard: rustc
// autoderefs `guard` through the guard's own `Deref`/`DerefMut` and projects the
// field at the pointee's offset, keeping the guard — and so the borrow count — alive
// until the end of its scope. The second `borrow_mut` after the scope is what
// proves the count came back: a guard that never released would panic there.
// ---
use std::cell::RefCell;

struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let cell = RefCell::new(Point { x: 1, y: 2 });
    {
        let mut guard = cell.borrow_mut();
        guard.x = 10;
        let y = guard.y;
        println!("x {} y {}", guard.x, y);
    }
    let again = cell.borrow_mut();
    println!("again {}", again.y);
}
