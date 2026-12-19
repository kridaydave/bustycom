// `fn view(s: &str) -> &OsStr { s.as_ref() }` — the conversion rustc answers with its
// unsized `&'a OsStr`, which borrows the very bytes the `&'a str` names. This build's
// `OsStr` is a sized struct that owns a `String`, so the same answer would be a
// reference to a copy that has to outlive the statement making it.
use std::ffi::OsStr;

fn view(s: &str) -> &OsStr {
    s.as_ref()
}

fn main() {
    println!("{:?}", view("hello"));
}
