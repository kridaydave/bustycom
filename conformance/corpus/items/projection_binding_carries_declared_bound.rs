// kind = "pass"
// stdout = "6\n"
// exit = 0
//
// An `impl` binds an associated type to a *projection*: `type Out` bound to
// `<Vec<T> as IntoIterator>::IntoIter`, under `trait IntoD { type Out: Iterator; }`.
// The obligation that promise creates is `<Vec<T> as IntoIterator>::IntoIter:
// Iterator`, and the only sentence in the crate that answers it is `IntoIterator`'s
// own declaration, where rustc writes `type IntoIter: Iterator<Item` binding
// `Item` to `Self::Item`. The iterator a `for` loop walks is the lowering's rather
// than a row, so there is no `impl Iterator` for the projection to be found in.
//
// Three clauses refused this program, and the third is the one that answered for
// it: a declaration bound that writes a binding was not counted as a bound at all
// (`Iterator` with an `Item` binding on the left, a bare `Iterator` on the right,
// never compared); and the promise was granted only to a projection over a bare
// parameter, so a concrete carrier never reached its own declaration.
//
// The `for` loop below is over a `Vec` rather than over `Out`: this build has no
// iterator *type* to instantiate a projection at, and the bound is what the case is
// about — an impl whose binding is a projection must typecheck without one.
// ---
trait IntoD {
    type Out: Iterator;
    fn out(self) -> Self::Out;
}

impl<T> IntoD for Vec<T> {
    type Out = <Vec<T> as IntoIterator>::IntoIter;
    fn out(self) -> Self::Out {
        self.into_iter()
    }
}

fn main() {
    let mut n = 0i64;
    for x in vec![1i64, 2, 3] {
        n += x;
    }
    println!("{}", n);
}
