// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A return type naming an instantiation of `Wrap<T>`: `Option<Wrap<&'static dyn
// E>>` is `struct Wrap<T> { inner: Vec<T> }` at a reference to a trait object,
// which `#1046` made an element row, so the signature registers and the program
// runs.
//
// A signature is read by registration, before the declaration's own field walk,
// so this position was answered `BUSTY001 `make` has no registered signature:
// registration and lowering disagree` — an internal code on a program rustc
// compiles — and then `#1047` refused it by name. Neither is the answer now: the
// row is a `pass` row and compares rustc 1.100.1's bytes.
//
// The three positions of one shape are kept apart because they are read by three
// different walks: a parameter and a return type by registration
// (`dyn_element_parameter_no_layout_refused.rs`), a body's annotation by the
// checker (`dyn_element_annotation_no_layout_refused.rs`), and a declaration's
// field by the field walk, which names the field (`enum_field_no_layout_refused.rs`).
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
