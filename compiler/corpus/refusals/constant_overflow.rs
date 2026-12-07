// Constant arithmetic that overflows its type. rustc refuses this at compile
// time (`arithmetic_overflow`), which is why it is a refusal here rather than a
// value that wraps.
fn main() {
    let b: i8 = 100 + 100;
    println!("{}", b);
}
