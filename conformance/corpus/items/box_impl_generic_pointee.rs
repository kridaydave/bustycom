// kind = "pass"
// stdout = "41 4\n"
// exit = 0
//
// A method of `impl<T: Trait> Trait for Box<T>` — serde's `impl<T: ?Sized +
// Serialize> Serialize for Box<T>` — called on a `Box<i64>` and on a `Box<Two>`. The
// block used to leave with `BUSTY002 a trait impl for Box<{type parameter}>`: a box
// was refused as a header because a method was reached through its pointee and not
// through the box. Two instantiations are here because the pointee is what the impl
// is for, and one alone would not tell a block keyed per instantiation from one
// keyed at the first call.
//
// The body forwards through the box (`(**self).sum()`) rather than answering a
// constant, so the row also pins the substitution of `&Box<T>` at an instantiation:
// with the receiver left as the template's, rustc-legal `sum` reports `no method
// named `sum` found for {type parameter}`.
// ---
trait Sum {
    fn sum(&self) -> i64;
}

impl Sum for i64 {
    fn sum(&self) -> i64 {
        *self
    }
}

struct Two(i64, i64);

impl Sum for Two {
    fn sum(&self) -> i64 {
        self.0 + self.1
    }
}

impl<T: ?Sized + Sum> Sum for Box<T> {
    fn sum(&self) -> i64 {
        (**self).sum() + 1
    }
}

fn main() {
    let a: Box<i64> = Box::new(40i64);
    let b: Box<Two> = Box::new(Two(1, 2));
    println!("{} {}", a.sum(), b.sum());
}
