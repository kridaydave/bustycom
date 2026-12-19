// kind = "error"
// code = "E0308"
//
// `str::cmp` takes `&str`, so a number argument is `E0308` in rustc and must stay
// one: the text walk is a different answer from the number walk, and a widening
// that named the method missing instead would be saying rustc has no `str::cmp`.
// ---
fn main() {
    println!("{:?}", "a".cmp(&1u8));
}
