// kind = "pass"
// stdout = "3 -3 1\n3 -3 2\n2 -2\nNaN inf\ntrue false false\nfalse true\n2 true\n"
// exit = 0
//
// `round`, `trunc` and the sign tests: the two roundings that are not `floor`
// (`round` is half **away from zero**, `trunc` is toward zero) and the two sign
// questions no comparison answers, because `-0.0 < 0.0` is false and a `NaN`
// answers nothing at all.
//
// `round` is `llvm.round` and `trunc` is `llvm.trunc`, each handed to libc's own
// entry point by the native backend (`round`/`roundf`, `trunc`/`truncf`) — C's
// `round` is half away from zero too, so the two agree bit for bit. Neither is
// `rint`, whose ties go to even. The sign tests read the bit above the exponent,
// the same integer read `is_finite` makes.
//
// Every line separates a neighbour: `0.5` from `-0.5` (the tie, in both
// directions), `-0.0` from `1.0` (the sign bit alone), `NAN` from
// `NEG_INFINITY` (a full exponent with nothing after it against a full one that
// the sign marks), and an infinity under `trunc`, which is the value itself.
// `rc.out`'s `1.5_f32.round()` is `2` — half away from zero, not to even.
// ---
fn main() {
    println!("{} {} {}", 2.5_f64.round(), (-2.5_f64).round(), 0.5_f64.round());
    println!("{} {} {}", 2.7_f32.round(), (-2.7_f32).round(), 1.5_f32.round());
    println!("{} {}", 2.7_f64.trunc(), (-2.7_f64).trunc());
    println!("{} {}", f64::NAN.round(), f64::INFINITY.trunc());
    println!("{} {} {}", (-0.0_f64).is_sign_negative(), 1.0_f64.is_sign_negative(), (-1.0_f64).is_sign_positive());
    println!("{} {}", f64::NAN.is_sign_negative(), f64::NEG_INFINITY.is_sign_negative());
    let x = 1.7_f64;
    let r = &x;
    println!("{} {}", r.round(), r.is_sign_positive());
}
