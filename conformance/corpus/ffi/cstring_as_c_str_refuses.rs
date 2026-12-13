// kind = "refuse"
// stdout = "3\n"
// exit = 0
// code = "BUSTY002"
//
// A refusal rustc does NOT make: `CString::as_c_str` is the one `CString` method
// this build cannot build a value for. Its answer is a `&CStr`, and `core::ffi::CStr`
// is declared here as a type whose body has no size (`busty_driver`'s prelude marks
// its layout `no_size`), so nothing in this build can hold one — the same wall that
// makes `into_boxed_c_str` undeclarable, since a `Box<CStr>` needs the fat pointer
// rustc's has. The header's `stdout` is what rustc prints and runs.
//
// The refusal names the method the program wrote rather than the intrinsic its
// declaration's body calls, so the diagnostic is about `CString::as_c_str` and not
// about `__busty_cstring_not_built`; the corpus test in `busty-driver` requires
// both the code and the phrase.
// ---
use std::ffi::CString;

fn main() {
    let text = CString::new("abc").unwrap();
    let borrowed = text.as_c_str();
    println!("{}", borrowed.to_bytes().len());
}
