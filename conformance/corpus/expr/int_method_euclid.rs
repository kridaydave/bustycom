// kind = "pass"
// stdout = "-3 2\n-2 1\n3 2\n2 6\nSome(1) None\nSome(-2) None\nSome(2) None\n-9223372036854775808 0\n-9223372036854775808 0\n(-9223372036854775808, true) (0, true)\n-100 127\n"
// exit = 0
//
// The euclidean division family: the quotient rounds toward negative infinity, and
// every wrapper of it answers its own overflow — the wrapping and overflowing shapes
// of `i64::MIN / -1`, and the `None` a checked division answers for a zero divisor.
// ---
// The euclidean division family: the quotient rounds toward negative infinity, and
// every wrapper of it answers its own overflow.
fn main() {
    println!("{} {}", (-7i64).div_euclid(3), (-7i64).rem_euclid(3));
    println!("{} {}", 7i64.div_euclid(-3), 7i64.rem_euclid(-3));
    println!("{} {}", (-7i64).div_euclid(-3), (-7i64).rem_euclid(-3));
    println!("{} {}", 20u32.div_euclid(7), 20u32.rem_euclid(7));
    println!("{:?} {:?}", 7i64.checked_rem(3), 7i64.checked_rem(0));
    println!("{:?} {:?}", 7i64.checked_div_euclid(-3), 7i64.checked_div_euclid(0));
    println!("{:?} {:?}", (-7i64).checked_rem_euclid(3), i64::MIN.checked_rem_euclid(-1));
    println!("{} {}", i64::MIN.wrapping_div(-1), i64::MIN.wrapping_rem(-1));
    println!("{} {}", i64::MIN.wrapping_div_euclid(-1), i64::MIN.wrapping_rem_euclid(-1));
    println!("{:?} {:?}", i64::MIN.overflowing_div(-1), i64::MIN.overflowing_rem(-1));
    println!("{} {}", 100i8.saturating_div(-1), i8::MIN.saturating_div(-1));
}
