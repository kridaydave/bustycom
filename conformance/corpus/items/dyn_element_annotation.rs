// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// A body's own annotation names an instantiation this build lays out: `Wrap<&dyn
// E>` is `struct Wrap<T> { inner: Vec<T> }` at a reference to a trait object, and
// a vector of `&dyn E` is an element of two words — the value's address beside its
// table's — which the element row now carries.
//
// This row was a refusal until that row existed. The checker had answered the
// annotation with no diagnostic at all (`ty_of` returned `None`, the body was
// dropped, and the pipeline reported `BUSTY001 the body of def 914 (main) was
// dropped with no diagnostic`), and the row was written to demand the refusal for
// the type the program wrote. The shape it refused is implemented, so the row now
// holds the annotation to rustc's behaviour instead: the walk that reads an
// annotation is still the subject, and a build that loses the element row fails
// here as a refusal where rustc prints `true`.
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
