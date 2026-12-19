// kind = "pass"
// stdout = "8 8\n8 8\n16 8\n"
// exit = 0
//
// A generic parameter instantiated at a fat pointer: `&T` at `T = &dyn Debug` is a
// thin word (8), at `T = &[u8]` a thin word (8), and at `T = [u8]` the fat pair
// (16) — that last line is the shape that must not move, because there `T` *is*
// the unsized type and rustc's answer is the two words.
//
// The substitution this calls is the one that used to lose the distinction: a
// `?Sized` parameter's argument was `&dyn Debug` and `&[u8]` for the first two
// calls and the object itself for the third, and all three read as the same shape,
// so the first two answered 16 as well.
// ---
use std::fmt::Debug;
use std::mem::{align_of, size_of};

fn borrowed<T: ?Sized>(_: &T) -> (usize, usize) {
    (size_of::<&T>(), align_of::<&T>())
}

fn main() {
    let n = 1u32;
    let object: &dyn Debug = &n;
    let (s, a) = borrowed(&object);
    println!("{} {}", s, a);

    let bytes = [1u8, 2];
    let slice: &[u8] = &bytes;
    let (s, a) = borrowed(&slice);
    println!("{} {}", s, a);

    let (s, a) = borrowed(slice);
    println!("{} {}", s, a);
}
