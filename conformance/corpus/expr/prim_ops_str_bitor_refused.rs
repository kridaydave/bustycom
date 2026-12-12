// kind = "error"
// code = "E0277"
//
// A subject outside every family the operators are implemented for. The refusal
// names the trait and the type, which is rustc's sentence, rather than reporting
// the associated type as the thing that disagreed — with no impl at all, there is
// no binding to disagree.
// ---
use core::ops::BitOr;

fn mask<T: BitOr<Output = T>>(a: T, b: T) -> T {
    a | b
}

fn main() {
    println!("{}", mask("hi", "x"));
}
