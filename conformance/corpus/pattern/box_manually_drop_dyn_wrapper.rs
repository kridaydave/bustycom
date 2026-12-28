// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// Box of a one-field ManuallyDrop wrapper unsizes to Box of the same wrapper
// around dyn Trait, and dispatch through the boxed object finds the concrete impl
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
trait Show { fn show(&self) -> i32; }
struct Val(i32);
impl Show for Val { fn show(&self) -> i32 { self.0 } }
struct Iter { inner: Box<NoDrop<dyn Show>> }
fn make() -> Iter { Iter { inner: Box::new(NoDrop::new(Val(7))) } }
fn main() {
    let it = make();
    println!("{}", it.inner.show());
}
