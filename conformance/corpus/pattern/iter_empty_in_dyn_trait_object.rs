// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// core::iter::empty() built into a ManuallyDrop wrapper behind a trait object
// settles its element from the object's Iterator Item binding
// ---
use core::mem::ManuallyDrop;
struct NoDrop<T: ?Sized>(ManuallyDrop<T>);
impl<T> NoDrop<T> { fn new(value: T) -> Self { NoDrop(ManuallyDrop::new(value)) } }
impl<T: ?Sized> core::ops::Deref for NoDrop<T> { type Target = T; fn deref(&self) -> &T { &self.0 } }
trait IterTrait<'a, T: 'a>: Iterator<Item = &'a T> {}
impl<'a, T: 'a, I> IterTrait<'a, T> for I where I: Iterator<Item = &'a T> {}
struct Iter<'a, T: 'a> { inner: Box<NoDrop<dyn IterTrait<'a, T> + 'a>> }
fn empty_iter<'a, T>() -> Iter<'a, T> {
    Iter { inner: Box::new(NoDrop::new(core::iter::empty())) }
}
fn main() { let _ = empty_iter::<i32>(); println!("ok"); }
