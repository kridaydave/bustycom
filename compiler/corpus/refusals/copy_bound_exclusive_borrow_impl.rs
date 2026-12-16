// The obligation `trait Num: Copy` puts on an impl, asked of an exclusive borrow.
// A `&mut u8` is never `Copy`: a copy of it would be two live exclusive
// references to one place, which is why rustc's builtin impl is `impl<T: ?Sized>
// Copy for &T` and covers the shared borrow alone. rustc's E0277 names the
// reference, not the `u8` it points at — the pointee's own `Copy` is what makes
// the hole invisible when the mutability word is never read.
trait Num: Copy {}

impl Num for &'static mut u8 {}

fn main() {}
