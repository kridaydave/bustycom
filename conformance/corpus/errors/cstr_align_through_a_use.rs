// kind = "error"
// code = "E0277"
//
// `align_of` carries the same implicit `T: Sized` bound `size_of` does, so a query
// over `CStr` is refused by the same rule and for the same reason: a type with no
// size has no alignment to report either. The `use` is the point of the case — the
// refusal is keyed on the def, so the bare name reaches it exactly as the qualified
// path does, and a route that was keyed on the written path would answer 1 here
// (the alignment this build's sized stand-in would carry) where rustc refuses.
//
// Measured on `a44e0a89d`, the tree before the def-keyed refusal (#289):
// this program compiles and prints `1`, the alignment of the sized stand-in,
// where rustc refuses the question. The `size_of` spelling of the same route
// printed `0` and is pinned by `errors/cstr_size_through_a_use`; the
// `align_of` spelling was the one nothing asked for.
// ---
use core::ffi::CStr;

fn main() {
    println!("{}", core::mem::align_of::<CStr>());
}
