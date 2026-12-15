// kind = "error"
// code = "E0308"
//
// A `&` pattern takes a shared borrow, so a `&mut` one does not match it, and this
// arm answers `E0308` at the pattern. Read through the writable borrow the program
// printed a value it was not allowed to have — the accept direction, which no case
// sees until one is written for it.
// ---
fn f(r: &mut u8) -> u8 {
    match r { &x => x }
}

fn main() {
    let mut v = 9u8;
    println!("{}", f(&mut v));
}
