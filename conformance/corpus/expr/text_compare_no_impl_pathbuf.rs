// kind = "error"
// code = "E0277"
//
// The same borrow held in a struct field, compared with an owned `PathBuf`:
// `&OsString` and `PathBuf` share no `PartialEq` impl in rustc, so the program is
// E0277. The field is the shape clap_lex's `&OsStr` field has, and master's
// permissive text rule compared it against anything that looked like text.
// ---
use std::ffi::OsString;
use std::path::PathBuf;

struct Arg<'s> {
    inner: &'s OsString,
}

fn main() {
    let owned = OsString::from("x");
    let a = Arg { inner: &owned };
    println!("{}", a.inner == PathBuf::from("x"));
}
