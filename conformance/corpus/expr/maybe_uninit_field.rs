// kind = "refuse"
// code = "BUSTY001"
// stdout = ""
// exit = 0
//
// `MaybeUninit` is declared by the prelude without a layout this build can build,
// so a field of that type is refused by name rather than by an anonymous
// "a generic item". This is itoa's buffer field, and the refusal says which type
// is missing.
// ---
use core::mem::MaybeUninit;

struct Buffer {
    bytes: [MaybeUninit<u8>; 40],
}

fn main() {
    println!("{}", 1);
}
