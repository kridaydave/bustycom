// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `alloc::ffi` is where rustc declares `CString`, and `std::ffi::CString` re-exports it.
// This build models the wrapper in `std`, so the `alloc` spelling is a `pub use` of the
// same byte buffer with the same trailing NUL.
//
// `alloc::ffi::CStr` is NOT a path in rustc either -- it is `core::ffi::CStr` -- so the
// re-export deliberately carries `CString` alone.
// ---
extern crate alloc;
use alloc::ffi::CString;

fn main() {
    let owned = CString::new("hi").unwrap();
    println!("{}", owned.as_bytes().len());
}
