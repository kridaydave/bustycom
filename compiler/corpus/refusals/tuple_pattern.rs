// A tuple binds by field in this build, not by pattern: `pair.0`, not
// `let (a, b) = pair;`. The refusal names the pattern rather than the tuple.
fn main() {
    let pair = (1u8, 2u8);
    let (a, b) = pair;
    println!("{} {}", a, b);
}
