// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// An inverted `clamp` at 128 bits, where the bounds are wider than the `i64` a
// printf argument takes: `min` is 2^63, so cutting it down to a 64-bit argument
// prints a bound that is not the one written. The message is rustc's and the
// bounds are printed at their own width; the location prefix this build omits is
// named in `compiler/corpus/README.md`.
// ---
fn main() {
    println!("before");
    let a: i128 = 5;
    let min: i128 = 9223372036854775808;
    let max: i128 = -1;
    println!("{}", a.clamp(min, max));
}
