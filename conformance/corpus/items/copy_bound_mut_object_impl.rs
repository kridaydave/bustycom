// kind = "error"
// code = "E0277"
// ---
// `&mut dyn Shape` is a mutable borrow like any other, so a trait asking `Copy` of
// it is owed nothing: the object behind the two words is irrelevant to the
// reference's own mutability, and `&dyn Shape` beside it is the spelling that is
// `Copy`.
trait Num: Copy {}

trait Shape {
    fn sides(&self) -> u8;
}

impl Num for &'static mut dyn Shape {}

fn main() {}
