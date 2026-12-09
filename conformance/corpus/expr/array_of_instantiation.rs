// kind = "pass"
// stdout = "4 3\n1000\n7\n"
// exit = 0
//
// An array's element is a type, and a written instantiation is one: `[v; N]` over
// `MaybeUninit::<u8>::uninit()` and over `MaybeUninit::<u16>::uninit()` are two
// arrays of two elements, each holding its own payload width — 1000 read back out
// of the `u16` element is 1000, not the 232 a `u8` element would hold.
// ---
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
