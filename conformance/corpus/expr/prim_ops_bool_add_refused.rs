// kind = "error"
// code = "E0277"
//
// `bool` is not one of the numeric families, so the arithmetic traits do not hold
// for it: `true + false` is rustc's E0277 and must not become a bound this build
// answers because `bool` implements the bit operators beside it.
// ---
use core::ops::Add;

fn total<T: Add<Output = T>>(a: T, b: T) -> T {
    a + b
}

fn main() {
    println!("{}", total(true, false));
}
