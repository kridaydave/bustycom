// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The same promise asked through an *impl selection* rather than through a
// declared bound: `trait IntoD { type Out: Marked; }` bounds its binding by
// `Marked`, the impl binds `Out` to `Wrap<<Vec<T> as IntoIterator>::IntoIter>`, and
// the only impl of `Marked` for `Wrap<I>` is generic with `I: Iterator` on its
// header. The obligation that leaves is `<Vec<T> as IntoIterator>::IntoIter:
// Iterator` — a projection over a concrete carrier — and the answer is
// `IntoIterator`'s own declaration, whose `IntoIter` binds `Item` to `Self::Item`
// inside an `Iterator` bound.
//
// serde_core's `MapDeserializer<'de, <Self as IntoIterator>::IntoIter, E>` is this
// shape one turn of the crank further out, and it is what refused to `resolve`
// there: nothing in the crate is an `impl Iterator` for that projection — the
// iterators a `for` loop walks are the lowering's — so the declaration is the only
// sentence that can answer it.
// ---
trait Marked {
    fn m(&self) -> i64;
}

trait IntoD {
    type Out: Marked;
}

struct Wrap<I: Iterator> {
    it: I,
}

impl<I: Iterator> Marked for Wrap<I> {
    fn m(&self) -> i64 {
        5
    }
}

impl<T> IntoD for Vec<T> {
    type Out = Wrap<<Vec<T> as IntoIterator>::IntoIter>;
}

fn main() {
    let v = vec![4i64];
    let mut n = 0i64;
    for x in v {
        n += x;
    }
    println!("{}", n + 3);
}
