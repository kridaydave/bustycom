// kind = "error"
// code = "E0277"
//
// `String::from` on an integer: rustc's `From<&str> for String` is the one impl
// this build has, and the trait bound it is missing is the same `E0277` either
// way.
// ---
fn main() {
    let s = String::from(1);
    println!("{}", s);
}
