// kind = "pass"
// stdout = "checked\n"
// exit = 0
//
// A crate's own method on a text type wins over the builtin surface. `clap_lex`
// writes its own `OsStrExt` with `starts_with`, `strip_prefix` and `split_once`, and
// the builtin `std::path`/`std::ffi` surface refused every name it does not
// implement — before the crate's own trait was ever consulted — so a method the
// crate declares for `OsStr` could not be called at all. The builtin surface now
// answers only for names no declaration carries.
//
// The body is never called: what this case holds is that the call type-checks, and
// a `&OsStr` value is not something this build can yet produce from a `&str`.
//
// ---
use std::ffi::OsStr;

trait Ext {
    fn starts_with(&self, prefix: &str) -> bool;
    fn tag(&self) -> &str;
}

impl Ext for OsStr {
    fn starts_with(&self, prefix: &str) -> bool {
        self.len() >= prefix.len() && prefix.len() > 0
    }

    fn tag(&self) -> &str {
        "text"
    }
}

fn described(s: &OsStr) -> bool {
    s.tag() == "text" && s.starts_with("-")
}

fn main() {
    println!("checked");
}
