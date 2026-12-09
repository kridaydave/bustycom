// itoa's `Buffer` holds `[MaybeUninit<u8>; 40]` and fills it with
// `[MaybeUninit::<u8>::uninit(); i128::MAX_STR_LEN]`. An array's element is a type,
// and a written instantiation is one: `MaybeUninit<u8>` and `MaybeUninit<u16>` are
// two different elements, and a repeat over a `Copy` struct is one store per
// element. The payload written into an element reads back at the width it was
// written at — 1000 comes back as 1000, not as the 232 a `u8` payload would hold.

use core::mem::MaybeUninit;

fn main() {
    let small = [MaybeUninit::<u8>::uninit(); 4];
    let wide = [MaybeUninit::<u16>::uninit(); 3];
    println!("{} {}", small.len(), wide.len());

    let mut cell = wide[1];
    cell.write(1000);
    println!("{}", unsafe { cell.assume_init() });

    let mut byte = small[0];
    byte.write(7);
    println!("{}", unsafe { byte.assume_init() });
}
