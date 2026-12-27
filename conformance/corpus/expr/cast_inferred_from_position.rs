// kind = "pass"
// stdout = "true 4\n"
// exit = 0
//
// ---
// An `as _` cast takes its target type from the position that expects the
// converted value: an argument's declared parameter and a `let` annotation.
// `serde_json`'s `partialeq_numeric!` writes `eq_i64(self, *other as _)` over
// `i8`, `i16`, `i32`, and `i64` alike.
fn take_i64(_v: i64) -> bool { true }
fn take_f64(_v: f64) -> bool { true }
fn from_arg(x: &i8, y: &f32) -> bool {
    take_i64(*x as _) && take_f64(*y as _)
}
fn from_let(x: i8) -> i64 {
    let n: i64 = x as _;
    n
}
fn main() {
    println!("{} {}", from_arg(&3, &2.5), from_let(4));
}
