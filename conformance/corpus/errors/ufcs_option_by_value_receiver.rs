// kind = "error"
// code = "E0308"
//
// `Option::unwrap` takes `self`, so the argument is the option and not a
// reference to one. `Option::unwrap(&mut o)` is a type mismatch on rustc, and the
// path form takes the receiver as written — nothing autoderefs the `&mut` away.
// `Option::unwrap(o)` compiles on both.
// ---
fn main() {
    let mut o: Option<i32> = Some(3);
    println!("{}", Option::unwrap(&mut o));
}
