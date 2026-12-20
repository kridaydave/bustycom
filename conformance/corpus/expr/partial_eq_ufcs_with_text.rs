// kind = "pass"
// stdout = "true false true\n"
// exit = 0
//
// `PartialEq::eq(a, b)` names its impl by **both** arguments: rustc settles `Self`
// from the first and the compared type from the second, so a `&OsStr` compared
// with a `&str` is `impl PartialEq<str> for OsStr` and the answer is the bytes.
// Reading the impl from the first argument alone answered the identity row, whose
// second parameter is `&OsStr` — the refusal clap_builder's own
// `impl PartialEq<str> for OsStr` is written as
// (`PartialEq::eq(self.as_os_str(), other)`, `src/builder/os_str.rs`).
// ---
fn main() {
    let o = std::ffi::OsStr::new("ab");
    println!("{} {} {}", PartialEq::eq(o, "ab"), PartialEq::eq(o, "ac"), o == "ab");
}
