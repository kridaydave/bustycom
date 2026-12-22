// The same miss on a declared struct: rustc's `E0599` for a struct names an
// associated function, never a variant — a struct has none — so the sentence says
// which function and which type, both of which exist under other names.
use std::ffi::OsString;

fn main() {
    let f = OsString::nope;
    let _ = f;
}
