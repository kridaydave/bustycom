// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` now resolves far enough that this program compiles: `new`
// copies the bytes behind a trailing NUL and `unwrap` answers the value, so the
// import and the call reach code the build can lay. This case refused the *import*
// rather than the value, which is why it flipped without the program changing a
// line — the buffer it builds is never observed here, and `3` is what both
// compilers print.
//
// What still refuses, probed rather than assumed: `{:?}` of the `CString` itself
// (the type has no `Debug` here), and `into_string`. `as_ptr` compiles and prints
// the block's address. Those are the shapes a case for the value would pin; this
// row pins only that the name and its constructor are reachable.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
