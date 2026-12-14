// kind = "pass"
// stdout = "1.5 13832806255468478464\ntrue NaN\nfalse\n"
// exit = 0
//
// A float method asked of a reference to the float is asked of the float. The
// `Ty::Float` arm of the method surface handed the emitter the receiver as it was
// written, so `r.abs()` on `r: &f64` was `BUSTY001 ... a store of 8 bytes into a
// 4-byte destination`, and `r.is_nan()` — whose destination is one byte — compiled
// and answered `false` for a `NaN`.
//
// The integer arm beside it had always read through the borrow; this row holds the
// same rule for both widths and for a destination of each size: a `double` answer,
// a `u64` answer, a `bool` answer and a `NaN` printed back.
// ---
fn main() {
    let v: f64 = -1.5;
    let r: &f64 = &v;
    println!("{} {}", r.abs(), r.to_bits());
    let n: f32 = f32::NAN;
    let s: &f32 = &n;
    println!("{} {}", s.is_nan(), s.abs());
    println!("{}", r.is_nan());
}
