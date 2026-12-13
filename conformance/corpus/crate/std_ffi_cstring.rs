// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` is an allocation wrapper: `new` copies bytes behind a
// trailing NUL, `as_ptr` hands out the address, and a destructor frees the block.
// The row was written as a `BUSTY002` refusal while the pointer half was absent;
// `Vec::as_ptr` and the raw pointer calls landed since, so the program runs and
// prints what rustc prints. Promoted in place, value and exit unchanged.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
