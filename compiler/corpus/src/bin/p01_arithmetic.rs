// Integer arithmetic with the usual operators, at four widths and both
// signednesses. Nothing here overflows: an overflowing `+` panics in rustc's
// debug build and wraps here, and that divergence is named in the corpus README
// rather than tested as agreement.
fn main() {
    let a: i32 = 7;
    let b: i32 = 3;
    println!("{} {} {} {} {}", a + b, a - b, a * b, a / b, a % b);
    let mut m: i64 = 1000000;
    m = m * 3;
    println!("{}", m);
    let neg: i32 = -9;
    println!("{} {} {}", neg, neg / 2, neg % 2);
    let e: i16 = 32000;
    println!("{}", e + 1);
    let u: u64 = 18446744073709551615;
    println!("{}", u);
    println!("{} {}", 5u8 * 2u8, 200u8 - 1u8);
    println!("{}", -(-5));
}
