// kind = "error"
// code = "E0277"
//
// A borrow of an `OsString` compared with an owned `String`. rustc has
// `PartialEq<str> for OsString` and `PartialEq<String> for OsString`, but no impl
// for the *borrow* against a `String`, so this is E0277 and neither program runs.
// Master compared the two texts byte for byte and printed `false`, a value rustc
// never produces because it refuses the program. The rule that answers it is the
// pair table in `text_pair_comparable`, which is rustc 1.99's impl list probed
// pair by pair.
// ---
use std::ffi::OsString;

fn main() {
    let o = OsString::from("x");
    let r: &OsString = &o;
    println!("{}", r == String::from("x"));
}
