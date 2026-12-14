// kind = "pass"
// stdout = "8 8\n"
// exit = 0
//
// A `&mut self` method of `impl<T: Grow> Grow for Box<T>`: the borrow a call on the
// box takes is the box's own (`&mut Box<i64>`), and the write the body makes through
// `(**self)` has to land in the caller's box. It is its own file because it is the
// mutable half of the receiver: the `&self` row next to it would still pass if the
// borrow were taken as a shared one and the write went to a copy.
// ---
trait Grow {
    fn grow(&mut self) -> i64;
}

impl Grow for i64 {
    fn grow(&mut self) -> i64 {
        *self = *self + 1;
        *self
    }
}

impl<T: ?Sized + Grow> Grow for Box<T> {
    fn grow(&mut self) -> i64 {
        (**self).grow()
    }
}

fn main() {
    let mut b: Box<i64> = Box::new(7i64);
    let first = b.grow();
    println!("{} {}", first, *b);
}
