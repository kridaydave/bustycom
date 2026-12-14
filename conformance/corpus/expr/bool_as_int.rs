// kind = "pass"
// stdout = "0\n1 13\n0\n"
// exit = 0
// ---
// ryu turns a decision into a number: `let mm_shift = (ieee_mantissa != 0 ||
// ieee_exponent <= 1) as u32;` — a `bool` cast to an integer, `1` or `0` and
// nothing else — beside `let even = (m2 & 1) == 0;` and its `as u8` reading. The
// mantissa's low bit and the exponent's floor decide a term of the algorithm's
// arithmetic, so the cast has to be the branch's value and not a predication of
// it.
fn main() {
    let mantissa = 0u32;
    let exponent = 2u32;
    let shift = (mantissa != 0 || exponent <= 1) as u32;
    println!("{}", shift);
    let m2 = 4u32;
    let even = (m2 & 1) == 0;
    println!("{} {}", even as u8, ((1u32 << 3) | 5u32) as u64 * (even as u64));
    let bits = 0x7ff0000000000000u64;
    println!("{}", (bits & 0x8000000000000000 != 0) as i32);
}
