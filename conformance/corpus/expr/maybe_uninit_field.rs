// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `MaybeUninit` lays out now: the prelude's own generic struct is registered like
// any other, so itoa's buffer field — a struct field holding an instantiation of a
// prelude generic — is a value this build builds.
// ---
use core::mem::MaybeUninit;

struct Buffer {
    bytes: [MaybeUninit<u8>; 40],
}

fn main() {
    println!("{}", 1);
}
