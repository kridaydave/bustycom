// kind = "pass"
// stdout = "1 true\n"
// exit = 0
//
// `Rc` is reachable through the `alloc` crate as well as through `std`: a crate
// that binds `extern crate alloc;` writes `use alloc::rc::Rc;` — proc-macro2 does
// exactly that at `src/marker.rs:1` — and reaches the same one `Rc` this build
// models. Before this path existed the import was refused by name
// (`an import of `alloc::rc` is not implemented in this build`), which is the wall
// that stops proc-macro2 before any of its code is read.
// ---
extern crate alloc;

use alloc::rc::Rc;

fn main() {
    let a = Rc::new(9i32);
    let w = Rc::downgrade(&a);
    println!("{} {}", Rc::strong_count(&a), w.upgrade().is_some());
}
