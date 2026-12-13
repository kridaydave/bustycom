// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` is an allocation wrapper: `new` copies bytes behind a trailing
// NUL, `as_ptr` hands out the address, and a destructor frees the block. This build
// has no destructor, builds no container that owns a buffer, and cannot even reach
// the pointer half — `Vec::as_ptr` and `ptr::null_mut` are both absent, so the buffer
// and the address cannot be written in Rust it accepts. Refused by name rather than
// declared as a name whose methods would have to guess.
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
