// kind = "pass"
// stdout = "18446744073709551615\ntrue\nfalse\ntrue\nfalse\ntrue\nfalse\n18446744073709551615\n"
// exit = 0
//
// Signed 128-bit compares whose high words are equal: the low words decide as
// magnitudes, so a value above `i64::MAX` with a zero high word is positive
// however large its low word reads as an `i64`.
// ---
pub fn main() {
    let a: i128 = 18446744073709551615i128;
    println!("{}", a);
    println!("{}", a > 0);
    println!("{}", a < 0);
    println!("{}", a >= 18446744073709551615i128);
    println!("{}", a <= 18446744073709551614i128);
    let neg: i128 = -1;
    println!("{}", neg < a);
    println!("{}", neg > a);
    println!("{}", a as u128);
}
