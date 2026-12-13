// kind = "pass"
// stdout = "+ff +FF 0xFF\n00000101 0b00000101 00000011\nff******|   FF    |\n==ab===|\nh\u00e9|h\u00e9    |\n0.333 1.2e3    1.2345E-4\n"
// exit = 0
//
// The spec's flags where the radix and the width cross: `+` on a hexadecimal
// placeholder is a sign on the digits (`+ff`) and on the upper-case ones too, `#`
// names the prefix in the case the digits are printed in (`0xFF` from `#X`), `0`
// zero-pads a binary or octal width (`00000101`, `00000011`), and a fill with an
// alignment works beside a radix (`ff******`, `   FF    `). The center alignment
// symbol fills with spaces where no fill character is named.
//
// The last two lines are the width counted in characters, not bytes: `{:.2}` of
// `héllo` is `hé` (two scalar values, three bytes) and `{:6.2}` pads that to six
// columns, so a leaf that truncated or padded by byte count prints a different
// line. The `f32` exponent forms are the same leaves at the other width
// (`0.333`, `1.2e3`, `1.2345E-4`), which is why they sit here rather than in
// `fmt/spec_surface`, whose floats are all `f64`.
// ---
fn main() {
    println!("{:+x} {:+X} {:#X}", 255u8, 255u8, 255u8);
    println!("{:08b} {:#010b} {:08o}", 5u8, 5u8, 9u16);
    println!("{:*<8x}|{:^9X}|", 255u32, 255u8);
    println!("{:=^7}|", "ab");
    println!("{:.2}|{:6.2}|", "h\u{e9}llo", "h\u{e9}llo");
    println!("{:.3} {:.1e} {:12.4E}", 1.0f32 / 3.0, 1234.5f32, 0.00012345f32);
}
