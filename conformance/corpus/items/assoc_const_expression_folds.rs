// kind = "pass"
// stdout = "15 4 255\n15 355\n"
// exit = 0
//
// An associated constant whose initialiser is an expression, folded twice: once by
// the layout pass for the array lengths that read it and once by the checker for the
// `println!` that prints it — which is why the numbers are printed *and* sized from.
// Both spellings are here: a trait's default (`MASK`, the mask of `Self::BITS`) and an impl's own
// (`DEC_EXP`, `f64::MAX_10_EXP` minus `f64::MANTISSA_DIGITS` as `i32`), the second
// of which is also the case where `Self::MANTISSA_DIGITS` inside an impl means the
// primitive's own constant rather than the impl it is written in.
//
// The pair is the point: a build that printed 15 and sized the struct from a
// different number, or that could fold one site and not the other, fails a line.
// ---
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
