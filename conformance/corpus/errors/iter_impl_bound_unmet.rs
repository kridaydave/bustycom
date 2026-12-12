// kind = "error"
// code = "E0599"
//
// An instantiation whose argument does not satisfy the impl's bound:
// `Backwards<Plain>` names `impl<I: Iterator> Iterator for Backwards<I>` and
// `Plain` is not an iterator. rustc says the method exists and its trait bounds
// were not satisfied, and this build has to say the same rather than claim no
// method of that name exists — the crate declares one.
// ---
struct Backwards<I> {
    inner: I,
}

impl<I: Iterator> Iterator for Backwards<I> {
    type Item = I::Item;
    fn next(&mut self) -> Option<I::Item> {
        self.inner.next()
    }
}

struct Plain {
    n: u32,
}

fn main() {
    let mut b = Backwards { inner: Plain { n: 0 } };
    let _ = b.next();
}
