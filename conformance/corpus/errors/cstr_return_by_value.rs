// kind = "error"
// code = "E0277"
//
// A function cannot return an unsized value: rustc's `E0277`, and this build used
// to accept the signature because the return type was the one written position no
// sizedness check looked at.
// ---
use core::ffi::CStr;

fn ret() -> CStr { loop {} }

fn main() {
    println!("{}", 1);
}
