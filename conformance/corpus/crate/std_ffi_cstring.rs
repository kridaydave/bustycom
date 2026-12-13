// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` now resolves: the import binds the type rustc's does, so a
// crate that builds one and never reads its pointer compiles and prints what rustc
// prints. The row was written as a refusal (`BUSTY002`) when the import was absent
// — the reason given then was that the pointer half (`Vec::as_ptr`, `ptr::null_mut`)
// was out of reach, which never decided this program's answer: it prints a constant.
// The case kept its path from the refusal it used to be (a corpus case is compared
// as a path, and a rename reads as a deletion), and the promotion asserts the
// program rather than the gap.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
