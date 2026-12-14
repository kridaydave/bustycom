// kind = "pass"
// stdout = "shared 10 10\nblocked\nexclusive\nvalue 15\nreplaced 15\nclone 20\ninner 20\n"
// exit = 0
//
// `RefCell`'s borrow count, as rustc keeps it: two shared borrows are legal, a
// mutable borrow is refused with `Err` while either is alive and with `Err` on a
// shared borrow while it is, and both counters come back when the guards' bindings
// end — which is why the mutable borrow after the block succeeds at all. The count
// is a field of the cell (`{ borrow: Cell<isize>, value: UnsafeCell<T> }`, the count
// first, rustc's layout), so the answer is the same program rather than a compile-time
// argument about which borrows could have coexisted: `borrow_mut` after `borrow` in
// the same scope is a run-time refusal here and a run-time panic in rustc, and the two
// print the same words.
//
// `replace` takes the mutable borrow for the length of its swap and gives it back,
// so it runs here with nothing outstanding.
// ---
use std::cell::RefCell;

fn main() {
    let c = RefCell::new(10u8);
    {
        let a = c.borrow();
        let b = c.borrow();
        println!("shared {} {}", *a, *b);
        match c.try_borrow_mut() {
            Ok(_) => println!("wrong"),
            Err(_) => println!("blocked"),
        }
    }
    {
        let mut m = c.borrow_mut();
        *m = *m + 5;
        match c.try_borrow() {
            Ok(_) => println!("wrong"),
            Err(_) => println!("exclusive"),
        }
    }
    {
        let v = c.borrow();
        println!("value {}", *v);
    }
    let old = c.replace(20);
    println!("replaced {}", old);
    {
        let g = c.borrow();
        let h = g.clone();
        let _ = h;
        println!("clone {}", *g);
    }
    println!("inner {}", c.into_inner());
}
