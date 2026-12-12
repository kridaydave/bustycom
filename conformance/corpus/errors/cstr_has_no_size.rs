// kind = "error"
// code = "E0277"
//
// `core::ffi::CStr` is unsized: rustc's is a slice of `c_char` behind a
// reference, so it only ever appears behind `&`. Every type argument in a call
// carries rustc's implicit `T: Sized`, and asking for its size is refused rather
// than answered — a number here would be a size for a value that cannot exist,
// and `size_of::<[CStr; 2]>()` would then answer 0 for both crates in the tree
// that take it.
// ---
fn main() {
    println!("{}", core::mem::size_of::<core::ffi::CStr>());
}
