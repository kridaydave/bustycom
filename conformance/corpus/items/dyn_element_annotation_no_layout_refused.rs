// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A body's own annotation names an instantiation of `Wrap<T>` whose field is a
// `Vec`: `Wrap<&dyn E>` is `struct Wrap<T> { inner: Vec<T> }` at a reference to a
// trait object. `#1046` gave a borrowed object the two-word element row `Ty::Dyn`
// already is, so this vector is carried and the program runs.
//
// The checker used to answer this with no diagnostic at all — the annotation's
// `ty_of` returned `None`, the body was dropped, and the pipeline reported
// `BUSTY001 the body of def 914 (`main`) was dropped with no diagnostic: the
// checker returned nothing and said nothing`. `#1047` then refused the written
// type by name here. Both are gone: the row is a `pass` row now and compares
// rustc 1.100.1's bytes.
// ---
extern crate alloc;
use alloc::vec::Vec;

pub trait E {}

pub struct Wrap<T> {
    pub inner: Vec<T>,
}

fn main() {
    let w: Option<Wrap<&dyn E>> = None;
    println!("{}", w.is_none());
}
