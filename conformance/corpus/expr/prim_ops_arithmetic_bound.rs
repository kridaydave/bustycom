// kind = "pass"
// stdout = "51\n51\n"
// exit = 0
//
// A generic function whose bounds are the five arithmetic traits, instantiated at
// a `u8` and an `i64`. rustc implements those traits for every numeric primitive
// and this build has no impl row to say so, so the bound is answered where the
// primitive's own impls live: the families are the point — `bool` has no `+`, and
// the case beside this one asks for that refusal.
// ---
use core::ops::{Add, Div, Mul, Rem, Sub};

fn chain<
    T: Copy + Add<Output = T> + Sub<Output = T> + Mul<Output = T> + Div<Output = T> + Rem<Output = T>,
>(
    a: T,
    b: T,
) -> T {
    (a + b) * b - a / b + a % b
}

fn main() {
    println!("{}", chain(9u8, 4u8));
    println!("{}", chain(9i64, 4i64));
}
