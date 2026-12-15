// An associated constant whose initialiser is an expression, folded by the layout
// pass and by the checker: a trait default (`(1 << Self::BITS) - 1`) and an impl's
// own (`f64::MAX_10_EXP - f64::MANTISSA_DIGITS as i32`), each read both as a length
// and as a printed value so the two sites cannot disagree.
trait Consts {
    const BITS: i32 = 4;
    const MASK: i32 = (1 << Self::BITS) - 1;
    const DEC_EXP: i32;
}

impl Consts for f64 {
    const DEC_EXP: i32 = f64::MAX_10_EXP - f64::MANTISSA_DIGITS as i32;
}

struct Masked {
    bits: [u8; f64::MASK as usize],
}

struct Shifted {
    span: [u8; (f64::DEC_EXP + 100) as usize],
}

fn main() {
    println!("{} {} {}", f64::MASK, f64::BITS, f64::DEC_EXP);
    println!("{} {}", core::mem::size_of::<Masked>(), core::mem::size_of::<Shifted>());
}
