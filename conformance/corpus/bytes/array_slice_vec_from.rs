// kind = "pass"
// stdout = "2 98\n"
// exit = 0
//
// `Vec::from` over a subslice of a byte string: the copy reads the pair the range
// built, which names a slot of the statement rather than a binding the crate had
// to write first. rustc prints the same two answers.
// ---
fn main() {
    let v: Vec<u8> = Vec::from(&b"ab"[..]);
    println!("{} {}", v.len(), v[1]);
}
