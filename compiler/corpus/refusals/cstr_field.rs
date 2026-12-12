// `core::ffi::CStr` is an unsized slice of `c_char` in rustc, and this build has no
// place for one: a field written as the type itself is refused by name, where a
// reference to it is the two words a signature can carry.
use core::ffi::CStr;

struct Holds {
    c: CStr,
    x: u8,
}

fn main() {
    println!("{}", 1);
}
