// kind = "pass"
// stdout = "6\n6\n"
// exit = 0
//
// Shifts as bounds, whose `Rhs` is a `u32` of its own rather than the subject: a
// primitive's shift accepts any integer count, so a `u8` shifted by a `u32` and
// answered as a `u8` is the impl rustc ships. The body shifts left first, then
// right, which is the grouping the parentheses make explicit.
// ---
use core::ops::{Shl, Shr};

fn both<T: Shl<u32, Output = T> + Shr<u32, Output = T>>(a: T) -> T {
    (a << 2u32) >> 1u32
}

fn main() {
    println!("{}", both(3u8));
    println!("{}", both(3i64));
}
