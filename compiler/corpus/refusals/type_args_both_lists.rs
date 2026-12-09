// Two type-argument lists in one call — one on the type and one on the function —
// are two spellings of one call, and this build reads one list. rustc reads the
// function's own list and refuses the shape as E0107; this build refuses the path
// by name rather than picking one of the two.
use core::mem::MaybeUninit;

fn main() {
    let mut cell = MaybeUninit::<u8>::uninit::<u8>();
    cell.write(7);
    println!("{}", unsafe { cell.assume_init() });
}
