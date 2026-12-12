// kind = "error"
// code = "E0277"
//
// A borrow of an `OsString` compared with an owned `OsString` built by a call:
// rustc declares `PartialEq<OsString> for OsString` and none for the borrow on
// either side, so this is E0277. The right-hand side is a call result and not a
// place, which is what makes this the value path of the comparison rather than
// the two-places path.
// ---
use std::ffi::OsString;

fn main() {
    let o = OsString::from("x");
    let r: &OsString = &o;
    println!("{}", r == OsString::new());
}
