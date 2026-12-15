// kind = "pass"
// stdout = "308 -307 53\n2 15 1024\n-1021 24\n38 -37\n668 true true true\n"
// exit = 0
//
// A float's own constants, of which rustc makes four floats and seven counts:
// `MAX_10_EXP`, `MIN_10_EXP`, `MANTISSA_DIGITS`, `RADIX`, `DIGITS`, `MAX_EXP`,
// `MIN_EXP` are integers and `EPSILON`, `MAX`, `MIN`, `MIN_POSITIVE` are values of
// the type. Only `NAN`, `INFINITY` and `NEG_INFINITY` were here, so every one of
// these was `E0599` — and `zmij`'s table length is `f64::MAX_10_EXP - … + 1`, which
// is why the counts are the part that matters: the struct above sizes itself from
// them, and a build that answered the constant but could not fold it into a length
// would print the numbers and fail to lay out.
// ---
struct Exp {
    mantissa_bits: [u8; f64::MANTISSA_DIGITS as usize],
    exp_range: [u8; (f64::MAX_10_EXP - f64::MIN_10_EXP) as usize],
}

fn main() {
    println!("{} {} {}", f64::MAX_10_EXP, f64::MIN_10_EXP, f64::MANTISSA_DIGITS);
    println!("{} {} {}", f64::RADIX, f64::DIGITS, f64::MAX_EXP);
    println!("{} {}", f64::MIN_EXP, f32::MANTISSA_DIGITS);
    println!("{} {}", f32::MAX_10_EXP, f32::MIN_10_EXP);
    println!("{} {} {} {}", core::mem::size_of::<Exp>(), f64::MAX > 1.0e308, f64::MIN < 0.0, f64::EPSILON > 0.0);
}
