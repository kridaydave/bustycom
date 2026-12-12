// kind = "pass"
// stdout = "7 7 7\nSome(5) None\n(3, false) (-32768, true)\n100 127 100\nNone Some(-5)\n(-9223372036854775808, true) (-5, false)\n(-56, true) (156, true)\n(56, true)\n-7 7\n"
// exit = 0
//
// The magnitude and negation families: `wrapping_abs`, `checked_abs`,
// `overflowing_abs`, `saturating_abs`, `checked_neg`, `overflowing_neg` and the
// `overflowing_*` arithmetic beside them, each at its own edge.
// ---
// The magnitude and negation families: `wrapping_abs`, `checked_abs`,
// `overflowing_abs`, `saturating_abs`, `checked_neg`, `overflowing_neg` and the
// `overflowing_*` arithmetic beside them, each at its own edge.
fn main() {
    println!("{} {} {}", (-7i64).abs(), (-7i64).wrapping_abs(), 7i64.wrapping_abs());
    println!("{:?} {:?}", (-5i8).checked_abs(), i8::MIN.checked_abs());
    println!("{:?} {:?}", (-3i16).overflowing_abs(), i16::MIN.overflowing_abs());
    println!("{} {} {}", (-100i8).saturating_abs(), i8::MIN.saturating_abs(), 100i8.saturating_abs());
    println!("{:?} {:?}", i64::MIN.checked_neg(), 5i64.checked_neg());
    println!("{:?} {:?}", i64::MIN.overflowing_neg(), 5i64.overflowing_neg());
    println!("{:?} {:?}", 100i8.overflowing_add(100), 100u8.overflowing_sub(200));
    println!("{:?}", (-100i8).overflowing_mul(2));
    println!("{} {}", 7i64.wrapping_neg(), (-7i64).unsigned_abs());
}
