// kind = "pass"
// stdout = "7\ntrue\n"
// exit = 0
//
// A `&T` whose pointee is itself a type parameter: `lift` is generic over `U`
// and borrows its value, so `show`'s `T` is `lift`'s `U` at every instantiation
// — `&T` at a parameter is the `ParamRef` its argument names, and the predicate
// that decides the reference recurses into that parameter rather than stopping
// at the shapes that happen to be concrete.
// ---
use core::fmt::Debug;

fn show<T: ?Sized + Debug>(x: &T) {
    println!("{:?}", x);
}

fn lift<U: Debug>(v: U) {
    show(&v);
}

fn main() {
    lift(7i64);
    lift(true);
}
