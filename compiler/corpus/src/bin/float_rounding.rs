// A float's rounding and its root: `floor`, `ceil` and `sqrt`, at both widths and
// at the three values a rounding could disagree about without an ordinary example
// showing it — a `NaN`, an infinity, and a negative zero under `ceil`.
//
// Every printed line is a value whose answer differs from its neighbour's: `-1.5`
// and `1.5` separate truncation from rounding, a negative root is the `NaN` rustc
// answers rather than a panic, and `2.0.sqrt() * 2.0.sqrt()` is the answer only a
// correctly-rounded root produces. The `f32` width is read through the bits it
// produced, because the digits of an `f32` are what rustc versions print
// differently.
pub fn main() {
    println!("{} {}", 1.5_f64.floor(), 1.5_f64.ceil());
    println!("{} {}", (-1.5_f64).floor(), (-1.5_f64).ceil());
    println!("{} {}", 2.0_f64.sqrt(), 9.0_f64.sqrt());
    println!("{}", 2.0_f64.sqrt() * 2.0_f64.sqrt() == 2.0000000000000004);
    println!("{} {}", 1.5_f32.floor(), 1.5_f32.ceil());
    println!("{}", 2.0_f32.sqrt().to_bits());
    println!("{} {} {}", f64::NAN.floor(), f64::NAN.ceil(), f64::NAN.sqrt());
    println!("{} {} {}", f64::INFINITY.floor(), f64::INFINITY.ceil(), f64::NEG_INFINITY.floor());
    println!("{}", (-0.0_f64).ceil());
    println!("{}", (-4.0_f64).sqrt());
    let borrow = 1.7_f64;
    let r: &f64 = &borrow;
    println!("{}", r.floor());
}
