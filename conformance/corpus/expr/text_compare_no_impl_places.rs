// kind = "error"
// code = "E0277"
//
// Both sides are places: a local holding the borrow and a local holding the
// owned value. A comparison of two places is answered before either is read as a
// value, so the pair table has to be asked there too — master's two-places path
// went straight to a `PartialEq` lookup and compiled the program.
// ---
use std::ffi::OsString;

fn main() {
    let o = OsString::from("x");
    let r: &OsString = &o;
    let q = OsString::from("x");
    println!("{}", r == q);
}
