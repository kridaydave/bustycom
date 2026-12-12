// kind = "pass"
// stdout = "-5\n-1.5\n255\nfalse\n"
// exit = 0
//
// The two unary traits as bounds, at the instantiations whose families differ:
// `Neg` holds for a signed integer and for a float, `Not` for an unsigned integer
// (255 is the bitwise complement of 0 in a `u8`) and for `bool`. The two negative
// cases beside this one are the same traits at types that do not implement them.
// ---
use core::ops::{Neg, Not};

fn flip<T: Neg<Output = T>>(a: T) -> T {
    -a
}

fn invert<T: Not<Output = T>>(a: T) -> T {
    !a
}

fn main() {
    println!("{}", flip(5i32));
    println!("{}", flip(1.5f64));
    println!("{}", invert(0u8));
    println!("{}", invert(true));
}
