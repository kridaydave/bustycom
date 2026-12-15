// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// This row was a refusal, and the *walk* is still the subject. It demanded the
// checker's refusal for an annotation naming an instantiation this build had no
// layout for (`Wrap<&dyn E>` is `struct Wrap<T> { inner: Vec<T> }` at a reference
// to a trait object). A reference to a trait object is two words and the element
// row carries them now, so the annotation is laid out and the program prints
// rustc's answer; a build that loses the row fails here as a refusal where rustc
// prints `true`.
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
