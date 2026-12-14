// kind = "pass"
// stdout = "[hello-world] hello-world\n"
// exit = 0
//
// `OsString::to_string_lossy` answers `Cow<str>`, and the borrowed variant it builds
// for UTF-8 text is the variant both a pattern and `as_ref` read. A `Cow` laid out as
// one struct field list would be written field by field here and read as a variant by
// every other site.
// ---
use std::ffi::OsString;

fn main() {
    let s: OsString = OsString::from("hello-world");
    let c = s.to_string_lossy();
    println!("[{}] {}", c.as_ref(), c);
}
