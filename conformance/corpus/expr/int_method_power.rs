// kind = "pass"
// stdout = "81 1024 -8\n1 1\nSome(27) None\n(81, false) (-29, true)\n-29 0\n81 127 -27\n-127 -8\n"
// exit = 0
//
// `pow` by repeated squaring, and the four overflow-reporting shapes beside it.
// `127i8.saturating_pow(2)` overflows in the base's own squaring, which is the case the
// flag has to catch.
// ---
// `pow` by repeated squaring, and the four overflow-reporting shapes beside it.
fn main() {
    println!("{} {} {}", 3i64.pow(4), 2u32.pow(10), (-2i64).pow(3));
    println!("{} {}", 7u8.pow(0), 1i64.pow(63));
    println!("{:?} {:?}", 3i8.checked_pow(3), 3i8.checked_pow(9));
    println!("{:?} {:?}", 3i8.overflowing_pow(4), 3i8.overflowing_pow(9));
    println!("{} {}", 3i8.wrapping_pow(9), 2u8.wrapping_pow(9));
    println!("{} {} {}", 3i8.saturating_pow(4), 127i8.saturating_pow(2), (-3i8).saturating_pow(3));
    println!("{} {}", (-127i8).saturating_pow(1), (-2i8).saturating_pow(3));
}
