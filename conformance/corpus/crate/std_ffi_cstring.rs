// kind = "pass"
// stdout = "3\n5\n2\ntrue\n"
// exit = 0
//
// `std::ffi::CString` was a `refuse` case — "`std::ffi` ships as a module and
// `CString` is not built in it" — and #459 modelled it as the allocation wrapper
// it is: a byte buffer behind a trailing NUL, with a destructor. The claim moves
// with the item, so this row is a `pass` now and every line is rustc's byte for
// byte.
//
// What the program pins is the wrapper rather than the plumbng: `new` accepts a
// string with no interior NUL and `as_bytes` reads the payload back at its real
// length (3), not at the buffer's, which is the one byte longer; `into_bytes`
// hands the payload out as an owned `Vec<u8>` (5) without the NUL; a second
// `new` and a drop in the same scope (2) release their blocks; and `new` on a
// string with an interior NUL answers `Err` (true) rather than truncating at the
// NUL, which is the behaviour a model that copies bytes can get wrong silently.
//
// Not pinned here because the build does not have them yet: `to_str` (E0599) and
// raw-pointer methods such as `is_null` on `as_ptr`'s result. Both refuse by name
// rather than answering wrongly.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", owned.as_bytes().len());

    let moved = CString::new("hello").unwrap().into_bytes();
    println!("{}", moved.len());

    let freed = CString::new("xy").unwrap();
    println!("{}", freed.as_bytes().len());

    println!("{}", CString::new("a\0b").is_err());
}
