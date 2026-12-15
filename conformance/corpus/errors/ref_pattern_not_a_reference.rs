// kind = "error"
// code = "E0308"
//
// `&p` is a reference pattern: the scrutinee has to be a reference. Against a
// plain `u8` rustc answers `E0308` at the pattern, and so does this — the value
// there is not something to read a `u8` out of.
// ---
fn main() {
    let n = 5u8;
    match n { &x => println!("{}", x), _ => {} }
}
