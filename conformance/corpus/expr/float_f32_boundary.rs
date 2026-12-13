// kind = "pass"
// stdout = "340282350000000000000000000000000000000 0 inf 0.000000000000000000000000000000000000000000001\n"
// exit = 0
//
// The other side of `refusals/float_f32_out_of_range.rs`: what rustc accepts in
// the same family, and what it holds. `f32::MAX` rounded up one ulp is still a
// finite `f32`; a value far below it rounds to zero and rustc says nothing (no
// lint, no error — an `overflowing_literals` finding would be a different unit);
// and an explicit `f64` literal cast to `f32` saturates rather than refusing,
// which is the distinction the suffix makes.
// ---
fn main() {
    let a: f32 = 3.4028235e38;
    let b = 1e-300f32;
    let c = 1e39f64 as f32;
    let d: f32 = 1e-45;
    println!("{} {} {} {}", a, b, c, d);
}
