// kind = "pass"
// stdout = "Some(2) Some(3)\n"
// exit = 0
//
// `core::iter::Filter<I, P>` named as an associated type's value, with the
// trait bound `type Ret: Iterator<Item = &'a T>` above it: syn's
// `FilterAttrs::Ret` is this shape, and the type behind the name is the
// sequence the chain materialises. The obligation that the materialised
// sequence is an `Iterator`, and that its `Item` is the element, is answered
// for `Vec` / `ChainSeq` in resolve.
// ---
trait F<'a> {
    type Ret: Iterator<Item = &'a u8>;
    fn go(self) -> Self::Ret;
}
fn keep(x: &&u8) -> bool {
    **x > 1
}
impl<'a> F<'a> for &'a [u8] {
    type Ret = core::iter::Filter<core::slice::Iter<'a, u8>, fn(&&u8) -> bool>;
    fn go(self) -> Self::Ret {
        self.iter().filter(keep)
    }
}
fn main() {
    let v = [1u8, 2, 3];
    let mut it = v.as_slice().go();
    println!("{:?} {:?}", it.next(), it.next());
}
