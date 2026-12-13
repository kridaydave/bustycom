// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` was a `refuse` case — "`std::ffi` ships as a module and
// `CString` is not built in it" — and the `CString` model landed, so the row moves
// with the item: the import resolves, the program builds, and the bytes are rustc's.
//
// The row is promoted in place rather than rewritten: the program is the one the
// refusal was written for, so the diff that retires the refusal is the header.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", owned.as_bytes().len());
}
