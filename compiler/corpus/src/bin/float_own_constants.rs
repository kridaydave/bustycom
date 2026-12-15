// A float's own constants: the seven counts (integers, `u32` and `i32`) and the
// four values. `zmij` sizes a table from `f64::MAX_10_EXP - f64::MIN_10_EXP`, so the
// length position is the one that matters.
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
