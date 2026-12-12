// kind = "error"
// code = "E0277"
//
// A tuple parameter whose element is unsized is `E0277` in rustc; the parameter
// check used to read only a parameter written as the unsized type itself, so
// `(CStr, u8)` slipped past it.
// ---
use core::ffi::CStr;

fn f(t: (CStr, u8)) -> u8 { t.1 }

fn main() {
    println!("{}", 1);
}
