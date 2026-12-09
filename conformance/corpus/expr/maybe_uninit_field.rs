// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// `MaybeUninit` is declared by the synthesised prelude without a layout this build
// can build, so an instantiation of it is refused by name rather than as "a generic
// item". This is itoa's buffer field.
// ---
use core::mem::MaybeUninit;

struct Buffer {
    bytes: [MaybeUninit<u8>; 40],
}

fn main() {
    println!("{}", 1);
}
