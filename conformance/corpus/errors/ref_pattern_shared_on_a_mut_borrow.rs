// kind = "error"
// code = "E0308"
//
// A `&` pattern takes a **shared** borrow, so a `&mut u8` does not match it, and
// the reference answers `E0308` at the pattern; `&mut x` is the spelling that
// matches one. Accepting the shared pattern here read the pointee out of a
// writable borrow and printed a value the program was not allowed to have, which
// is the one direction no corpus row sees.
// ---
fn f(r: &mut u8) -> u8 {
    match r { &x => x }
}

fn main() {
    let mut v = 9u8;
    println!("{}", f(&mut v));
}
