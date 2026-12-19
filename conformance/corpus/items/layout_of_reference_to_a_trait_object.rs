// kind = "pass"
// stdout = "16 8\n8 8\n8 8\n8 8\n16 8\n"
// exit = 0
//
// A reference to a fat pointer is a thin pointer. `&dyn Debug` is the object's
// address beside its table, 16 bytes, and the reference to **that value** is one
// word: rustc answers 8 for `&&dyn Debug` and 8 for `&mut &dyn Debug`.
//
// This build answered 16 for both, because a written `&T` at a `T` that is itself
// a trait object was read as the object again — the outer `&` disappeared, so the
// type was `&dyn Debug` and its size the pair's. The two neighbours that were
// always right are here to keep them right: `&*const dyn Debug` is a thin word
// over the raw fat pointer (the raw pair has a sized spelling of its own), and
// `*const dyn Debug` is the pair.
//
// A wrong width here is not a wrong number: a struct with a `&&dyn` field was
// laid out at twice the width of the value written into it.
// ---
use std::fmt::Debug;
use std::mem::{align_of, size_of};

fn main() {
    println!("{} {}", size_of::<&dyn Debug>(), align_of::<&dyn Debug>());
    println!("{} {}", size_of::<&&dyn Debug>(), align_of::<&&dyn Debug>());
    println!("{} {}", size_of::<&mut &dyn Debug>(), align_of::<&mut &dyn Debug>());
    println!("{} {}", size_of::<&*const dyn Debug>(), align_of::<&*const dyn Debug>());
    println!("{} {}", size_of::<*const dyn Debug>(), align_of::<*const dyn Debug>());
}
