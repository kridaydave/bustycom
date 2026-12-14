// kind = "pass"
// stdout = "-151 0\n-22 8388613\n-151 8388609\n"
// exit = 0
// ---
// ryu's `f2d` picks its two working values in one `let` over an `if`: `let (e2,
// m2) = if ieee_exponent == 0 { (…, ieee_mantissa) } else { (…, (1u32 <<
// MANTISSA_BITS) | ieee_mantissa) };`. Each arm builds a tuple, the pattern takes
// both fields out, and the subnormal and normal arms differ in a shift-or the
// destructuring has to keep — the multi-value return ryu's entry point is written
// around.
const MANT_BITS: u32 = 23;
const BIAS: i32 = 127;

fn f2d(mantissa: u32, exponent: u32) -> (i32, u32) {
    let (e2, m2) = if exponent == 0 {
        (1 - BIAS - MANT_BITS as i32 - 2, mantissa)
    } else {
        (exponent as i32 - BIAS - MANT_BITS as i32 - 2, (1u32 << MANT_BITS) | mantissa)
    };
    (e2, m2)
}

fn main() {
    let (a, b) = f2d(0, 0);
    println!("{} {}", a, b);
    let (c, d) = f2d(5, 130);
    println!("{} {}", c, d);
    let pair = f2d(1, 1);
    println!("{} {}", pair.0, pair.1);
}
