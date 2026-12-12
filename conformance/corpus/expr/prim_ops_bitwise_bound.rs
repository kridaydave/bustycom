// kind = "pass"
// stdout = "7\n7\ntrue\n"
// exit = 0
//
// The three bit operators as bounds, at two integer widths and at `bool`. `bool`
// is the interesting instantiation: rustc implements the bit operators for it and
// nothing else of the arithmetic set, which is what makes `true & false` legal
// while `true + false` is not.
// ---
use core::ops::{BitAnd, BitOr, BitXor};

fn mix<T: Copy + BitAnd<Output = T> + BitOr<Output = T> + BitXor<Output = T>>(a: T, b: T) -> T {
    (a & b) | (a ^ b)
}

fn main() {
    println!("{}", mix(6u8, 3u8));
    println!("{}", mix(6u32, 3u32));
    println!("{}", mix(true, false));
}
