// kind = "pass"
// stdout = "16 8\n8 8\n8 8\n8 8\n"
// exit = 0
//
// The same rule one shape over: `&[u8]` is a fat pointer — an address beside a
// length — and it is a *value*, so the reference to it is one thin word. rustc
// answers 8 for `&&[u8]` and 8 for `&mut &[u32]`.
//
// This build's `Ty::Slice` is both spellings at once (a slice and a reference to
// one are the same pair of words), so `&` over one was read as the pair again and
// answered 16. The unsized `[T]` now has a spelling of its own, exactly as `str`
// and `dyn Trait` already had, and a reference over the value collapses no
// further.
//
// `&&str` is the neighbour that was already right — `&str` is its own type here,
// not a `str` behind a reference — and the first line is the guard: `&[u8]`
// itself stays 16.
// ---
use std::mem::{align_of, size_of};

fn main() {
    println!("{} {}", size_of::<&[u8]>(), align_of::<&[u8]>());
    println!("{} {}", size_of::<&&[u8]>(), align_of::<&&[u8]>());
    println!("{} {}", size_of::<&mut &[u32]>(), align_of::<&mut &[u32]>());
    println!("{} {}", size_of::<&&str>(), align_of::<&&str>());
}
