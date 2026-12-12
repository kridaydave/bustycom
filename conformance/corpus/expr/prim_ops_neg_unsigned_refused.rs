// kind = "error"
// code = "E0277"
//
// `Neg` belongs to the signed numbers, so an unsigned integer does not satisfy
// it. Accepting the bound here would let `-a` inside the body print a wrapped
// value where rustc refuses the instantiation.
// ---
use core::ops::Neg;

fn flip<T: Neg<Output = T>>(a: T) -> T {
    -a
}

fn main() {
    println!("{}", flip(5u8));
}
