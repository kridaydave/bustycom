// kind = "error"
// code = "E0308"
//
// The equality's cross-type row is not the ordering's. `impl PartialEq<str> for OsStr`
// exists, so `PartialEq::eq(o, "ab")` is legal (`partial_eq_ufcs_with_text.rs`), but
// `Ord::cmp` and `PartialOrd::partial_cmp` declare `other: &Self` and have no pair
// with `str` — rustc refuses `Ord::cmp(o, "ab")` as `E0308`. The coercion written
// for the equality answered it, which compiled a program rustc rejects.
// ---
fn main() {
    let o = std::ffi::OsStr::new("ab");
    println!("{:?}", Ord::cmp(o, "ab"));
}
