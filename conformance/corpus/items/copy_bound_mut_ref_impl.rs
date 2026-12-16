// kind = "error"
// code = "E0277"
// ---
// An exclusive borrow is not `Copy`: a copy of a `&mut` would be two live exclusive
// references to one place, so rustc's builtin impl is `impl<T: ?Sized> Copy for &T`
// and covers the shared borrow alone. `trait Num: Copy` therefore makes `impl Num
// for &mut u8` a promise nothing keeps, which rustc refuses with E0277.
//
// The discriminator is the pointer's mutability word and not its pointee: `u8` is
// `Copy`, and the reference to it is not.
trait Num: Copy {}

impl Num for &'static mut u8 {}

fn main() {}
