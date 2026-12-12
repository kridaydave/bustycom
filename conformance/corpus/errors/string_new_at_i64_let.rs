// kind = "error"
// code = "E0308"
//
// The same hole reached through an annotated `let`: `String::new()` has its own
// type and an `i64` binding is not it.
// ---
fn main() {
    let n: i64 = String::new();
    println!("{}", n);
}
