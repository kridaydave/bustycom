// kind = "error"
// code = "E0308"
//
// An `if let` whose pattern is another type's constructor: rustc's "mismatched
// types", reported here against the pattern the `if let` was lowered to.
// ---
fn main() {
    let n = 5i64;
    if let Some(v) = n {
        println!("{v}");
    }
}
