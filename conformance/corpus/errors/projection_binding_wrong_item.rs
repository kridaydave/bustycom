// kind = "error"
// code = "E0271"
//
// The other refusal half: the binding a declaration writes is *compared*, not
// merely counted. The trait below bounds `Out` by `Iterator` and pins that
// iterator's `Item` to `u8`, and the impl binds `Out` to
// `<Vec<i64> as IntoIterator>::IntoIter`, whose `Item` is `i64` by the very rule
// this change taught the build — the declaring trait binds `Item` to `Self::Item`,
// and a `Vec<i64>`'s item is `i64`. rustc's code for resolving a binding is E0271:
// "expected `IntoIter<i64>` to be an iterator that yields `u8`, but it yields
// `i64`".
//
// This is the case a widened bound-check loses first: once
// `<Vec<i64> as IntoIterator>::IntoIter: Iterator` is answered from the declaration,
// the `Item` the declaration pinned has to be answered too, and a build that counts
// the binding without reading it accepts this program.
// ---
trait Nums {
    type Out: Iterator<Item = u8>;
    fn lead(self) -> u8;
}

impl Nums for Vec<i64> {
    type Out = <Vec<i64> as IntoIterator>::IntoIter;
    fn lead(self) -> u8 {
        7
    }
}

fn main() {
    let v = vec![7i64];
    println!("{}", v.lead());
}
