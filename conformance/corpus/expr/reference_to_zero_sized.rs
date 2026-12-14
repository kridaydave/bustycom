// kind = "pass"
// stdout = "8 4\n"
// exit = 0
//
// A reference to a zero-sized type. rustc guarantees only that such a reference is
// non-null and aligned and hands out a dangling constant, so every consumer of one
// is a store, a pass or an identity read: the four shapes here are a borrow of a
// place (`&z`), a `&Z` stored in a struct and read back out of it, a `&Z` passed to
// a function, and a starred read of a `Copy` pointee, which is a copy of nothing.
// This build used to refuse the borrow outright ("a reference to the zero-sized
// type `Z`"), which hid no consumer — the guard was a blanket "no ZST place" rather
// than a protection — and `Box<Z>`, `Vec<Z>`, `[Z; N]` and a call passing a ZST by
// value keep their own guards, because each of those needs a size a ZST has not.
// ---
#[derive(Clone, Copy)]
struct Z;

struct Seen<'a> {
    r: &'a Z,
}

fn take(r: &Z) -> u32 {
    let _ = r;
    7
}

fn main() {
    let z = Z;
    let r = &z;
    let s = Seen { r: &z };
    let t = take(&z);
    let d = *r;
    let _ = d;
    let _ = s.r;
    println!("{} {}", t + 1, 4);
}
