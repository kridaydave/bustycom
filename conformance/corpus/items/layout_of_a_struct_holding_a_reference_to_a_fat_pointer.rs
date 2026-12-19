// kind = "pass"
// stdout = "8 8 41\n8 8 3\n"
// exit = 0
//
// A struct field holding a reference to a fat pointer, built and read back: the
// field is one word, so the struct is 8 bytes at alignment 8, and the value read
// out of it is the number the object was made from.
//
// This is where the wrong width stops being a wrong number and becomes a wrong
// read: on master the same field was laid out at 16 — the width of the pair it
// points at rather than of the reference — while the value written into it was
// one word, so the struct's size and its contents disagreed. rustc prints 8 and
// the value behind the reference; so does this.
// ---
use std::fmt::Debug;
use std::mem::{align_of_val, size_of_val};

struct Holder<'a> {
    r: &'a &'a (dyn Debug + 'a),
}

struct SliceHolder<'a> {
    s: &'a &'a [u8],
}

fn main() {
    let n = 41u32;
    let object: &dyn Debug = &n;
    let holder = Holder { r: &object };
    println!("{} {} {:?}", size_of_val(&holder), align_of_val(&holder), holder.r);

    let bytes = [1u8, 2, 3];
    let slice: &[u8] = &bytes;
    let slices = SliceHolder { s: &slice };
    println!("{} {} {}", size_of_val(&slices), align_of_val(&slices), slices.s.len());
}
