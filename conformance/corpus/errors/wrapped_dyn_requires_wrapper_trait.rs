// kind = "error"
// code = "E0277"
//
// A plain `Box<dyn IterTrait>` requires the boxed concrete type — the wrapper
// `NoDrop` — to implement `IterTrait`; transparent peeling belongs only to a
// target written through the wrapper (`Box<NoDrop<dyn IterTrait>>`). TBE-478:
// this build accepted the program rustc refuses.
// ---
use std::iter;
use std::mem::ManuallyDrop;
use std::ops::{Deref, DerefMut};
#[repr(transparent)]
struct NoDrop<T: ?Sized>(ManuallyDrop<T>);
impl<T> NoDrop<T> { fn new(value: T) -> Self { NoDrop(ManuallyDrop::new(value)) } }
impl<T: ?Sized> Deref for NoDrop<T> { type Target = T; fn deref(&self) -> &T { &self.0 } }
impl<T: ?Sized> DerefMut for NoDrop<T> { fn deref_mut(&mut self) -> &mut T { &mut self.0 } }
trait TrivialDrop {}
impl<T> TrivialDrop for iter::Once<T> {}
trait IterTrait: Iterator<Item = u8> {}
impl<I: Iterator<Item = u8>> IterTrait for I {}
fn make() -> Box<dyn IterTrait> { Box::new(NoDrop::new(iter::once(7u8))) }
fn main() { let _ = make(); }
