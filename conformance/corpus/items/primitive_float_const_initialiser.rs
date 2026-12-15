// kind = "pass"
// stdout = "0.0000000000000002220446049250313\n0.000000000000000000000000000000000000011754944\ntrue true\n53\n-inf\n"
// exit = 0
// ---
//
// A float primitive's own constant as a `const` initialiser. The table in
// `busty_store::primitive_const` carries all fourteen of them on each float, and
// the checker builds one as `from_bits` of its pattern rather than as a written
// float literal (a literal carrying `inf`/`NaN` is the shape the finaliser lints),
// so an initialiser is a value only if that expression is one. `EPS` and
// `SMALLEST` are the two the printed digits pin — the innermost `f64` gap and the
// smallest `f32` above zero — and `HUGE`/`TINY` are compared rather than printed
// because `f64::MAX` prints three hundred digits.
//
// The counts are integers on a float and fold through the same table, so `DIGITS`
// is here to keep the two kinds apart: a build that answered only the counts
// would print `53` and refuse the first line.
const EPS: f64 = f64::EPSILON;
const SMALLEST: f32 = f32::MIN_POSITIVE;
const HUGE: f64 = f64::MAX;
const TINY: f32 = f32::MIN;
const DIGITS: u32 = f64::MANTISSA_DIGITS;
const DOWN: f64 = f64::NEG_INFINITY;

fn main() {
    println!("{}", EPS);
    println!("{}", SMALLEST);
    println!("{} {}", HUGE > 1.0e308, TINY < 0.0);
    println!("{}", DIGITS);
    println!("{}", DOWN);
}
