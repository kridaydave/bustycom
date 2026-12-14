// kind = "pass"
// stdout = "true false true false\ntrue\n"
// exit = 0
//
// `f32::is_nan` / `f64::is_nan`: the builtin float table did not carry the name,
// so every call was `BUSTY002 a float method this build does not implement
// (\`is_nan\`)` — including ryu's `Float::is_nonfinite`, whose body for `f64` is
// exactly `self.is_nan()`.
//
// The answer is `fcmp uno x, x`, which is the comparison no ordering can express:
// a `NaN` is unordered with itself and nothing else is. Both widths print, because
// the `f32` arm rides on the single-precision compare in
// `expr/float_f32_compare.rs` — with the double compare it would have said false.
// ---
fn main() {
    println!("{} {} {} {}", f64::NAN.is_nan(), 1.5f64.is_nan(), f32::NAN.is_nan(), 1.5f32.is_nan());
    let n: f64 = f64::NAN;
    println!("{}", n.is_nan());
}
