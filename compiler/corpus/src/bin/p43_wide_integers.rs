//! `u128` and `i128`: the two widths every 128-bit division route needs.
//!
//! The program pins the arithmetic (`+ - * / %` and the shifts and bit
//! operators), the limits, the two casts that go through the widening every
//! 128-bit algorithm writes — `x as u64` and `(x as u64) as u128` — the
//! comparisons, and `parse`, which is the one path where a value above `u64::MAX`
//! arrives from outside. Every printed value is rustc's.

fn main() {
    let one: u128 = 1;
    let wide: u128 = (one << 127) + (one << 64) + 12345;
    println!("{}", wide);
    println!("{}", wide / 3);
    println!("{}", wide % 1000000007);
    println!("{}", wide >> 64);
    println!("{}", (wide as u64) as u128);
    println!("{}", wide & 0xffff_ffff);
    println!("{}", wide | one);
    println!("{}", wide ^ wide);
    println!("{}", wide.wrapping_mul(wide));
    println!("{}", u128::MAX);
    println!("{}", u128::MIN);

    let negative: i128 = -(1i128 << 100);
    println!("{}", negative);
    println!("{}", negative / 7);
    println!("{}", negative % 7);
    println!("{}", -negative);
    println!("{}", i128::MIN / 2);
    println!("{}", i128::MIN % 10);
    println!("{}", i128::MAX);
    println!("{}", i128::MIN);
    println!("{}", i128::MAX - 1);
    println!("{}", (i128::MIN as u128) >> 120);
    println!("{}", -1i128 as u128);

    let small: i128 = -300;
    println!("{}", small as i8);
    println!("{}", small as i16);
    println!("{}", small as u8);
    println!("{}", small as i64);
    println!("{}", small as u128);
    let byte: u8 = 200;
    println!("{}", byte as i128);
    println!("{}", (byte as i128) * -1);

    println!("{} {} {} {}", wide > one, negative < one as i128, wide == wide, negative != one as i128);
    println!("{}", comparer(5u128, 6u128));

    let text = "340282366920938463463374607431768211455";
    let parsed: u128 = match text.parse() {
        Ok(value) => value,
        Err(_) => 0,
    };
    println!("{}", parsed);
    let too_big: u128 = match "340282366920938463463374607431768211456".parse() {
        Ok(value) => value,
        Err(_) => 7,
    };
    println!("{}", too_big);
    let signed: i128 = match "-170141183460469231731687303715884105728".parse() {
        Ok(value) => value,
        Err(_) => 0,
    };
    println!("{}", signed);
    let bad: i128 = match "nope".parse() {
        Ok(value) => value,
        Err(_) => -1,
    };
    println!("{}", bad);
}

fn comparer(a: u128, b: u128) -> u128 {
    if a < b {
        b - a
    } else {
        a - b
    }
}
