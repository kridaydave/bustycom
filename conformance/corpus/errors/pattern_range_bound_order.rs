// kind = "error"
// code = "E0030"
//
// ---
// A range pattern is a pair of bounds, so the pair has its own error: `9..=1`
// names no value at all, and rustc reports E0030 rather than the mismatched-type
// or out-of-range error either end would get on its own.
//
// The failure this guards is a build that let the pair through: the test is two
// comparisons, `x >= 9 && x <= 1`, and that is *false* for every `i64` — so the
// program compiles, runs, and silently takes the wildcard arm for a value the
// reader wrote a range for. Silent agreement with the wildcard is the worst form
// of this bug, which is why the order is checked where the bounds are read.
fn main() {
    let n: i64 = 5;
    match n {
        9..=1 => println!("inside"),
        _ => println!("outside"),
    }
}
