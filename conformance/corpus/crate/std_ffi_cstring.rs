// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
//
// `std::ffi::CString` is an allocation wrapper: `new` copies bytes behind a trailing
// NUL, `as_ptr` hands out the address, and a destructor frees the block. It was
// refused by name while this build had no destructor and no container that owns a
// buffer; #459 modelled the buffer, the address and the destructor, so the program
// is the case now and the refusal became a promotion in place.
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
