// kind = "error"
// code = "E0277"
//
// An array is sized when its element is, so `c: [CStr; 1]` holds an unsized value
// in place: rustc's `E0277`. The field check used to read only a field written as
// the unsized type itself.
// ---
use core::ffi::CStr;

struct H2 {
    c: [CStr; 1],
}

fn main() {
    println!("{}", 1);
}
