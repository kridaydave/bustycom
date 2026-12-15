// kind = "refuse"
// code = "BUSTY002"
// phrase = "`Wrap<&dyn E>` has no layout in this build"
// stdout = "true\n"
// exit = 0
//
// A body's own annotation names an instantiation this build cannot lay out:
// `Wrap<&dyn E>` is `struct Wrap<T> { inner: Vec<T> }` at a reference to a trait
// object, and a vector of `&dyn E` is an element shape this build does not carry.
//
// The checker used to answer this with no diagnostic at all — the annotation's
// `ty_of` returned `None`, the body was dropped, and the pipeline reported
// `BUSTY001 the body of def 914 (`main`) was dropped with no diagnostic: the
// checker returned nothing and said nothing`. An annotation is not the
// declaration that wrote the field, so it gets the refusal for the type the
// program wrote rather than the field's sentence.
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
