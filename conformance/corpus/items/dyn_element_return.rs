// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A return type naming an instantiation this build lays out: `Option<Wrap<&dyn
// E>>` is a vector of trait-object references behind an option, and the element's
// two-word row is what a signature needs to be registrable at all.
//
// A signature is read by registration, before the declaration's own field walk, so
// this position used to be answered `BUSTY001 `make` has no registered signature:
// registration and lowering disagree` — an internal code on a program rustc
// compiles. The element row exists now, so the position is registered and the
// program prints rustc's answer.
//
// The positions of one shape are kept apart because three different walks read
// them: a return type by registration (here), a body's annotation by the checker
// (`dyn_element_annotation.rs`), and a declaration's field by the field walk, which
// names the field (`enum_field_dyn_element.rs`).
// ---
extern crate alloc;
use alloc::vec::Vec;

pub trait E {}

pub struct Wrap<T> {
    pub inner: Vec<T>,
}

fn make() -> Option<Wrap<&'static dyn E>> {
    None
}

fn main() {
    println!("{}", make().is_none());
}
