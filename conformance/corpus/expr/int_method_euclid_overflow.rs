// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// `div_euclid` of the smallest value by -1: the one quotient the width has no
// answer for, so rustc panics and ends at 101 rather than wrapping.
// ---
// `div_euclid` of the smallest value by -1: the one quotient the width has no
// answer for, so rustc panics and ends at 101 rather than wrapping.
fn main() {
    println!("before");
    let a: i64 = i64::MIN;
    let d: i64 = -1;
    println!("{}", a.div_euclid(d));
}
