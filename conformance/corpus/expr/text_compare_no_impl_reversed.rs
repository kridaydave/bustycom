// kind = "error"
// code = "E0277"
//
// The refused pair written the other way round: an owned `OsString` on the left
// and the borrow on the right. rustc answers E0277 for this direction exactly as
// it does for the borrow-on-the-left one, and master compared both. The left side
// is a call result, so this one reaches the comparison through its left operand
// rather than its right.
// ---
use std::ffi::OsString;

fn main() {
    let o = OsString::from("x");
    let r: &OsString = &o;
    println!("{}", OsString::from("x") == r);
}
