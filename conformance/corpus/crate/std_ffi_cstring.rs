// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` is an allocation wrapper: `new` copies bytes behind a trailing
// NUL, `as_ptr` hands out the address, and a destructor frees the block. This was
// refused by name until the type was modelled — the buffer, the address and the
// destructor — and the case is now promoted: it compiles and prints what rustc prints.
// It is kept because the import, the one method and the print are the smallest
// program that reaches the type at all.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
