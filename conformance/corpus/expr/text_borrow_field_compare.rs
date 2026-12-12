// kind = "pass"
// stdout = "true true\n"
// exit = 0
//
// A text borrow held in a struct field, compared with a `&str` while it is read as
// a value: rustc compares through `PartialEq<str> for OsString`. Master refuses this
// case outright — `a comparison between `&OsString` and `&str` (one of them is not
// text)` — so it is the proof of this branch and not a pin: it must fail before the
// change and pass after it. The `&OsString` shape is a proxy for clap_lex's own
// `&OsStr` field, which cannot be written here until the prelude can make an
// `&OsStr` at all.
// ---
use std::ffi::OsString;

struct Arg<'s> {
    inner: &'s OsString,
}

fn main() {
    let owned = OsString::new();
    let a = Arg { inner: &owned };
    println!("{} {}", a.inner.is_empty(), a.inner == "");
}
