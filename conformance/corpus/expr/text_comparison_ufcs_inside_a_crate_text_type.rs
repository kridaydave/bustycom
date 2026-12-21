// kind = "pass"
// stdout = "true false\n"
// exit = 0
//
// A crate's own text type forwards its comparison to `std::ffi::OsStr`'s bytes,
// which is clap_builder's `impl PartialEq<OsStr> for str` (`src/builder/os_str.rs`).
// Two definitions share the name `OsStr` here — the crate's struct and the
// prelude's unsized type — and the qualified call inside the body has to be read
// from both of its operands: the subject-only lookup answered the crate's row and
// then reported `expected &OsStr, found &OsStr`, naming one type twice for two
// different types.
// ---
struct OsStr {
    name: String,
}

impl OsStr {
    fn as_os_str(&self) -> &std::ffi::OsStr {
        std::ffi::OsStr::new(self.name.as_str())
    }
}

impl PartialEq<OsStr> for str {
    fn eq(&self, other: &OsStr) -> bool {
        PartialEq::eq(self, other.as_os_str())
    }
}

fn main() {
    let o = OsStr { name: String::from("hi") };
    println!("{} {}", PartialEq::eq("hi", &o), PartialEq::eq("no", &o));
}
