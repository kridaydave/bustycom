// kind = "error"
// code = "E0308"
//
// `String::from(..)` is a `String`, and an `i64` parameter is not where a
// `String` goes. This build read the constructor at the call and answered with
// its own type without comparing it to the position's, so the call compiled and
// printed the fat pointer's bytes as an `i64`.
// ---
fn count(n: i64) -> i64 {
    n
}

fn main() {
    println!("{}", count(String::from("ab")));
}
