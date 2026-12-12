// kind = "error"
// code = "E0277"
//
// A binding is a place with a size even when the initialiser is a generic
// forwarder that never returns: rustc's `E0277`. The annotation is what makes the
// program invalid, so the answer comes from the written type.
// ---
use core::ffi::CStr;

fn make<T>() -> T { loop {} }

fn main() {
    let c: CStr = make();
    println!("{}", 1);
}
