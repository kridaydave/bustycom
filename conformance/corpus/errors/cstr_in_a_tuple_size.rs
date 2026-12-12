// kind = "error"
// code = "E0277"
//
// A tuple is sized only when every element is, so `size_of::<(CStr, u8)>()` is
// rustc's `E0277`. This build answered `1`: the tuple layout adds up its members
// and `CStr`'s stand-in is zero-sized, so the walk produced a number for a type
// rustc refuses to give one. The fix is the recursive question — does this type
// place an unsized one by value — asked of the type argument.
// ---
use core::ffi::CStr;

fn main() {
    println!("{}", core::mem::size_of::<(CStr, u8)>());
}
