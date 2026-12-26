// kind = "pass"
// stdout = "Some(1)\n"
// exit = 0
//
// A blanket impl whose `where` clause writes its `Item` binding on a subtrait:
// `I: DoubleEndedIterator<Item = &'a T> + ExactSizeIterator<Item = &'a T>` owes
// the trait's `Iterator<Item = &'a T>` supertrait, because rustc's
// `DoubleEndedIterator: Iterator` inherits the binding. syn's blanket
// `impl<'a, T, I> IterTrait<'a, T> for I` is this shape.
// ---
trait Walk<'a, T: 'a>: Iterator<Item = &'a T> {
    fn first(&mut self) -> Option<&'a T> {
        self.next()
    }
}

impl<'a, T, I> Walk<'a, T> for I
where
    T: 'a,
    I: DoubleEndedIterator<Item = &'a T> + ExactSizeIterator<Item = &'a T>,
{
}

fn main() {
    let v = [1u8, 2, 3];
    let mut it = v.iter();
    println!("{:?}", it.first());
}
