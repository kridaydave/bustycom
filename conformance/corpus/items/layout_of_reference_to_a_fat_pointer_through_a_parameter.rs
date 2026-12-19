// kind = "refuse"
// code = "BUSTY002"
// stdout = "8 8\n8 8\n"
// exit = 0
//
// `&T` at a parameter instantiated at a fat pointer, and the refusal that keeps a
// wrong width off the board. `T = &dyn Debug` is a value of two words, so rustc's
// `size_of::<&T>()` is 8; this build's instantiation records one spelling for a
// fat-pointer value and for the unsized type it points at, so the substitution
// answers the pair and the number would be 16 — a width rustc never gives.
//
// The shape is therefore refused by name rather than answered, which is the
// direction this build takes everywhere else it cannot be right. `T = [u8]`, where
// the pair *is* rustc's answer, is a separate case.
//
// The first two lines are the part that works and are here so the refusal cannot
// widen past the shape it names: `&&dyn Debug` and `&mut &dyn Debug` written
// directly are 8 and 8.
// ---
use std::fmt::Debug;
use std::mem::{align_of, size_of};

fn borrowed<T: ?Sized>(_: &T) -> (usize, usize) {
    (size_of::<&T>(), align_of::<&T>())
}

fn main() {
    println!("{} {}", size_of::<&&dyn Debug>(), align_of::<&&dyn Debug>());
    let n = 1u32;
    let object: &dyn Debug = &n;
    let (s, a) = borrowed(&object);
    println!("{} {}", s, a);
}
