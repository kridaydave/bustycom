// kind = "pass"
// stdout = "56713727820156410583378015929864556563\n222172488\n9223372036854775809\n12345\n12345\n0\n-181092942889747057356671886482 -2 1267650600228229401496703205376\n-85070591730234615865843651857942052864\ntrue true true\n-44 -300 212\n"
// exit = 0
//
// 128-bit arithmetic and the casts around it: division and remainder (which the
// backend lowers through libgcc's `__udivti3`), a shift past 64 bits, the bit
// operators, and a cast down to `u64` and back — the shape every 128-bit
// division route in the ecosystem is written in.
// ---
fn main() {
    let wide: u128 = (1u128 << 127) + (1u128 << 64) + 12345;
    println!("{}", wide / 3);
    println!("{}", wide % 1000000007);
    println!("{}", wide >> 64);
    println!("{}", (wide as u64) as u128);
    println!("{}", wide & 0xffff_ffff);
    println!("{}", wide ^ wide);
    let negative: i128 = -(1i128 << 100);
    println!("{} {} {}", negative / 7, negative % 7, -negative);
    println!("{}", i128::MIN / 2);
    println!("{} {} {}", wide > 1u128, negative < 0i128, negative != 0i128);
    let small: i128 = -300;
    println!("{} {} {}", small as i8, small as i16, small as u8);
}
