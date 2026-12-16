// kind = "pass"
// stdout = "true false false\nfalse true true\ntrue false false\nfalse false\ntrue\n"
// exit = 0
//
// `f32::is_finite` / `f64::is_finite`: the builtin float table did not carry the
// name, so the call was `BUSTY002 a float method this build does not implement
// (is_finite)` — serde_core's `WithDecimalPoint` is exactly this, `if
// self.0.is_finite()` before it decides whether to append a `.0`.
//
// The answer is the exponent's every-bit-set, complemented: a full exponent is
// `Inf` or `NaN` and nothing else is. It is read in the integer domain — bitcast,
// shift, mask, compare — rather than as `fabs(x) < inf`, because an ordered
// comparison is false for a `NaN` on *both* sides and would need a float constant
// in read-only data; the shift-and-mask is the same read `classify` makes.
//
// Every line is a value whose answer differs from its neighbour: `1.5` and
// `INFINITY` differ only in the exponent's bits, `NAN` differs from both, and
// `0.0` beside `-0.0` differs only in the sign bit — which the mask drops, so a
// rule that tested the sign would answer `false` for `-0.0`. The fourth line's two
// values are computed at run time, so a fold at compile time cannot be what passes
// it, and the last line is the receiver behind a reference.
// ---
fn main() {
    println!("{} {} {}", 1.5f64.is_finite(), f64::INFINITY.is_finite(), f64::NEG_INFINITY.is_finite());
    println!("{} {} {}", f64::NAN.is_finite(), 0.0f64.is_finite(), (-0.0f64).is_finite());
    println!("{} {} {}", 1.5f32.is_finite(), f32::INFINITY.is_finite(), f32::NAN.is_finite());
    let mut total: f64 = 1.0;
    total = total * 1e308 * 10.0;
    println!("{} {}", total.is_finite(), (total / 0.0).is_finite());
    let borrow = 2.5f64;
    let r: &f64 = &borrow;
    println!("{}", r.is_finite());
}
