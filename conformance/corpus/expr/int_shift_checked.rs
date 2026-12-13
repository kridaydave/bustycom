// kind = "pass"
// stdout = "Some(144)\nNone\nSome(25)\nNone\nSome(-64)\nSome(1152921504606846976)\nNone\nSome(170141183460469231731687303715884105728)\nNone\nSome(-1)\nSome(-128)\n"
// exit = 0
//
// `checked_shl` and `checked_shr` answer the empty option for a count at or beyond
// the width, which is the one place the shift family reports anything: the shift
// itself is the wrapping one. The count is a `u32`, so `count` below is read from a
// variable, and a signed receiver shifts arithmetically to the right — `-1i8` by
// seven stays `-1` and `-255i64` by two is `-64`.
// ---
fn main() {
    let byte: u8 = 200;
    println!("{:?}", byte.checked_shl(1));
    println!("{:?}", byte.checked_shl(8));
    println!("{:?}", byte.checked_shr(3));
    let count: u32 = 9;
    println!("{:?}", byte.checked_shr(count));
    let negative: i64 = -255;
    println!("{:?}", negative.checked_shr(2));
    println!("{:?}", negative.checked_shl(60));
    println!("{:?}", negative.checked_shl(64));
    let top: u128 = 1;
    println!("{:?}", top.checked_shl(127));
    println!("{:?}", top.checked_shl(128));
    let ones: i8 = -1;
    println!("{:?}", ones.checked_shr(7));
    println!("{:?}", ones.checked_shl(7));
}
