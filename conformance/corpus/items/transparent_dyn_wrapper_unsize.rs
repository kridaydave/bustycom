// kind = "pass"
// stdout = "Some(7)\n"
// exit = 0
//
// A `#[repr(transparent)]` one-field wrapper (`syn`'s `NoDrop<T>`) around a
// concrete iterator, boxed as `Box<NoDrop<dyn IterTrait>>`: the box unsizes the
// wrapped concrete type, and the wrapper's own deref is what exposes the
// iterator. This build refused the coercion as E0277 on the wrapper itself
// (`NoDrop: Iterator` is not satisfied: `dyn IterTrait` carries
// `Iterator::next` in its vtable) because an open wrapped type was taken to
// keep a table of its own.
// ---
use std::iter;
use std::mem::ManuallyDrop;
use std::ops::{Deref, DerefMut};

#[repr(transparent)]
struct NoDrop<T: ?Sized>(ManuallyDrop<T>);

impl<T> NoDrop<T> {
    fn new(value: T) -> Self
    where
        T: TrivialDrop,
    {
        NoDrop(ManuallyDrop::new(value))
    }
}

impl<T: ?Sized> Deref for NoDrop<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: ?Sized> DerefMut for NoDrop<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

trait TrivialDrop {}
impl<T> TrivialDrop for iter::Empty<T> {}
impl<T> TrivialDrop for iter::Once<T> {}

trait IterTrait: Iterator<Item = u8> {}
impl<I: Iterator<Item = u8>> IterTrait for I {}

struct Iter {
    inner: Box<NoDrop<dyn IterTrait>>,
}

fn empty_iter() -> Iter {
    Iter { inner: Box::new(NoDrop::new(iter::once(7u8))) }
}

fn main() {
    let mut it = empty_iter();
    println!("{:?}", it.inner.next());
}
