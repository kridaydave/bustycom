// kind = "error"
// code = "E0277"
//
// The residual this case exists to keep closed. The size refusal used to be keyed
// on the *written path*, so `use core::ffi::CStr;` followed by a bare `CStr` reached
// `size_of` as an ordinary zero-layout ADT and **answered 0** where rustc is `E0277`
// — a wrong number, printed, from a route nothing in the corpus took. The refusal is
// keyed on the def now, so the import is irrelevant: this answers `E0277`, and
// `errors/cstr_size_through_a_use` and `errors/cstr_size_through_a_type_alias` are
// the two spellings that used to escape.
// ---
use core::ffi::CStr;

fn main() {
    println!("{}", core::mem::size_of::<CStr>());
}
