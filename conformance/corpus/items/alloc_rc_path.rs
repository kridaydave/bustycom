// kind = "pass"
// stdout = "2 2 true\n1 2\n1\n"
// exit = 0
//
// `use alloc::rc::{Rc, Weak};` names the handles `use std::rc::…` names. The
// `alloc` crate is bound by `extern crate alloc;` and its `rc` module is a
// re-export of `std::rc`, not a second model: the clone written through the
// `alloc` spelling is the handle the count sees, and leaving the clone's scope
// takes that count from 2 to 1 — a second model under another path would drop a
// different block and print 2 on the last line. proc-macro2 asks for this path
// and not the `std` one (`src/marker.rs:1`, `use alloc::rc::Rc;`), and a
// re-export is the only answer that keeps one identity across the two spellings.
// ---
extern crate alloc;
use alloc::rc::{Rc, Weak};

fn main() {
    let a: Rc<i32> = Rc::new(7);
    {
        let b = Rc::clone(&a);
        let w: Weak<i32> = Rc::downgrade(&a);
        println!("{} {} {}", Rc::strong_count(&a), Rc::strong_count(&b), Rc::ptr_eq(&a, &b));
        println!("{} {}", Rc::weak_count(&a), w.strong_count());
    }
    println!("{}", Rc::strong_count(&a));
}
