// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// `self.inner.into_iter()` — the vector lives in a *field* of a `self` the method
// takes by value, which is `proc-macro2`'s `impl<T> IntoIterator for
// RcVecBuilder<T>` (`rcvec.rs:129`). The field is taken out as `base.field` used by
// value is: a move that cuts the slot, so the buffer changes hands once and the
// parent's release finds nothing there if it ever runs.
//
// The build refused this shape by name ("an `into_iter()` by value on a vector that
// is not a name … has no binding to empty") because a field has no binding to empty,
// and the answer it wanted was the move `take_fields_out` already makes. The three
// restrictions are that path's: a field behind a reference is E0507, one under a
// `Drop` parent is E0509, and one something still borrows is E0505 — not a refusal
// of the surface.
// ---
struct Builder<T> {
    inner: Vec<T>,
}

struct Owned<T> {
    inner: std::vec::IntoIter<T>,
}

impl<T> Iterator for Owned<T> {
    type Item = T;
    fn next(&mut self) -> Option<T> {
        self.inner.next()
    }
}

impl<T> IntoIterator for Builder<T> {
    type Item = T;
    type IntoIter = Owned<T>;
    fn into_iter(self) -> Owned<T> {
        Owned { inner: self.inner.into_iter() }
    }
}

fn main() {
    let b = Builder { inner: vec![1u8, 2, 3] };
    let mut n = 0u8;
    for x in b {
        n += x;
    }
    println!("{}", n);
}
