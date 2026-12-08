// `MaybeUninit` is declared by the prelude without a layout this build can build,
// so a field of that type is refused by name rather than as "a generic item".
use core::mem::MaybeUninit;

struct Buffer {
    bytes: [MaybeUninit<u8>; 40],
}

fn main() {
    println!("{}", 1);
}
