// kind = "error"
// code = "E0277"
//
// A float is numeric and is not integral: the bit operators belong to the
// integers and `bool`, so `f64: BitOr` does not hold. The complement of the pass
// case, which uses the same bound at a `u8`.
// ---
use core::ops::BitOr;

fn mask<T: BitOr<Output = T>>(a: T, b: T) -> T {
    a | b
}

fn main() {
    println!("{}", mask(1.5f64, 2.5f64));
}
