// kind = "pass"
// stdout = "before\n"
// exit = 101
//
// A `clamp` whose bounds are inverted: rustc asserts that the lower bound is at
// most the upper one before it reads either, so the program ends with its panic and
// status 101 having printed the line before it. The message is rustc's; the location
// prefix this build omits is named in `compiler/corpus/README.md`.
// ---
// A `clamp` whose bounds are inverted: rustc asserts `min <= max` before it reads
// either, so the program ends with its panic and status 101 having printed the line
// before it. The message is rustc's; the location prefix this build omits is named
// in `compiler/corpus/README.md`.
fn main() {
    println!("before");
    let a: i64 = 5;
    let low: i64 = 10;
    let high: i64 = 3;
    println!("{}", a.clamp(low, high));
}
