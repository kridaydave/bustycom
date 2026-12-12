// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// An inverted `clamp` at 128 bits, where the bounds are wider than the `i64` a
// printf argument takes: `min` is 2^63, so cutting it down to a 64-bit argument
// prints a bound that is not the one written. The assertion beside it is what makes
// this case more than the message: a module that carries both kinds of panic must
// declare the writer each one uses exactly once, which is a redefinition `clang`
// refuses when it sees two. The message is rustc's; the location prefix this build
// omits is named in `compiler/corpus/README.md`.
// ---
fn check(n: i128) {
    assert!(n > 0, "a positive bound");
}

fn main() {
    println!("before");
    let a: i128 = 5;
    let min: i128 = 9223372036854775808;
    let max: i128 = -1;
    if a > 3 {
        check(a);
    }
    println!("{}", a.clamp(min, max));
}
