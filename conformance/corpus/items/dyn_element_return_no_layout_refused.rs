// kind = "refuse"
// code = "BUSTY002"
// phrase = "`Wrap<&dyn E>` has no layout in this build"
// stdout = "true\n"
// exit = 0
//
// A return type naming an instantiation this build cannot lay out. A signature is
// read by registration, before the declaration's own field walk, so this position
// was answered `BUSTY001 `make` has no registered signature: registration and
// lowering disagree` — an internal code on a program rustc compiles — rather than
// by the refusal for the type the program wrote.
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
