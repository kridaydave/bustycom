// kind = "pass"
// stdout = "true true\n"
// exit = 0
// ---
//
// rustc's `impl PartialEq<OsStr> for str` and `impl PartialEq<str> for OsStr`:
// a builtin `str` compared with an OS string, each side's bytes read as the
// other's text. clap writes both by hand — `impl PartialEq<std::ffi::OsStr> for
// Str { PartialEq::eq(self.as_str(), other) }` and its mirror — and the
// trait-qualified call needs the floor impl or it answers with the crate's own
// `impl PartialEq<Str> for str` and reads `expected &Str, found &OsStr`.
struct Str {
    v: String,
}

impl Str {
    fn as_str(&self) -> &str {
        &self.v
    }
}

impl PartialEq<Str> for str {
    fn eq(&self, other: &Str) -> bool {
        PartialEq::eq(self, other.as_str())
    }
}

impl PartialEq<std::ffi::OsStr> for Str {
    fn eq(&self, other: &std::ffi::OsStr) -> bool {
        PartialEq::eq(self.as_str(), other)
    }
}

impl PartialEq<Str> for std::ffi::OsStr {
    fn eq(&self, other: &Str) -> bool {
        PartialEq::eq(self, other.as_str())
    }
}

fn main() {
    let s = Str { v: String::from("x") };
    let os = std::ffi::OsStr::new("x");
    println!("{} {}", s == *os, *os == s);
}
