// kind = "pass"
// stdout = "6 3 1\n"
// exit = 0
//
// `held.items.iter()` where the field is an `Rc<Vec<u8>>`: rustc's probe
// autoderefs the `Rc` and finds `Vec::iter` on the pointee, and this build's
// `iter` is its own dispatch rather than a declared method, so the walk now names
// the pointee's place through the pointer's own word and asks the dispatch of it —
// the same place `(*held.items).iter()` reads. Before that the name was an
// `E0599` for a method rustc finds, which is where `proc-macro2`'s
// `RcVec::iter` (`self.inner.iter()` over an `Rc<Vec<T>>`) stopped the crate.
// ---
use std::rc::Rc;

struct Holder {
    items: Rc<Vec<u8>>,
}

fn main() {
    let held = Holder { items: Rc::new(vec![1u8, 2, 3]) };
    let mut total = 0u32;
    for byte in held.items.iter() {
        total += *byte as u32;
    }
    println!("{} {} {}", total, held.items.len(), held.items[0]);
}
