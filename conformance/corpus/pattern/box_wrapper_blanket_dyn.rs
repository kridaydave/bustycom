// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// a Box over a ManuallyDrop wrapper around dyn Trait built through a blanket
// IterTrait impl unsizes and resolves the vtable at the concrete iterator
// ---
use core::mem::ManuallyDrop;
struct NoDrop<T: ?Sized>(ManuallyDrop<T>);
impl<T> NoDrop<T> {
    fn new(value: T) -> Self { NoDrop(ManuallyDrop::new(value)) }
}
impl<T: ?Sized> core::ops::Deref for NoDrop<T> {
    type Target = T;
    fn deref(&self) -> &T { &self.0 }
}
trait IterTrait<'a, T: 'a>: Iterator<Item = &'a T> {}
struct PrivateIter<'a, T, P> { slice: core::slice::Iter<'a, (T, P)> }
impl<'a, T, P> Iterator for PrivateIter<'a, T, P> {
    type Item = &'a T;
    fn next(&mut self) -> Option<&'a T> {
        match self.slice.next() {
            Some(pair) => Some(&pair.0),
            None => None,
        }
    }
}
impl<'a, T: 'a, I> IterTrait<'a, T> for I where I: Iterator<Item = &'a T> {}
struct Iter<'a, T: 'a> { inner: Box<NoDrop<dyn IterTrait<'a, T> + 'a>> }
fn make<'a, T, P>(slice: &'a [(T, P)]) -> Iter<'a, T> {
    Iter { inner: Box::new(NoDrop::new(PrivateIter { slice: slice.iter() })) }
}
fn main() {
    let v = [(1, 2)];
    let _ = make(&v);
    println!("ok");
}
