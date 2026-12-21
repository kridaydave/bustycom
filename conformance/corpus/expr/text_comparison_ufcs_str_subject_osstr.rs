// kind = "pass"
// stdout = "true false false true\n"
// exit = 0
//
// The mirror of `partial_eq_ufcs_with_text.rs`: `PartialEq::eq(a, b)` with a
// `str` subject and an `OsStr` operand is rustc's `impl PartialEq<OsStr> for
// str`, the bytes. It is the pair clap_builder's own text type asks for inside
// `impl PartialEq<OsStr> for str` (`PartialEq::eq(self, other.as_os_str())`,
// `src/builder/os_str.rs`). The operator spelling (`"ab" == o`) already answered
// it; the trait-qualified one read the operand as itself, not as the `&str` view
// of its bytes, and refused the program with `E0277 str: PartialEq`.
// ---
fn main() {
    let o = std::ffi::OsStr::new("ab");
    println!("{} {} {} {}", PartialEq::eq("ab", o), PartialEq::eq("ac", o), PartialEq::ne("ab", o), "ab" == o);
}
