// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` was a `refuse` case — an allocation wrapper whose `new` copies
// bytes behind a trailing NUL — and the item exists now, so the claim moves with it.
// This program keeps what the refusal was about: the construction that owns the
// buffer. The pointer half (`as_ptr`, and the destructor behind the free) is still
// not expressible, and a case that read it would still be a refusal; this one does
// not, and rustc's `3` is the answer either compiler gives.
//
// The `stdout` and `exit` lines are what rustc does with this program.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
