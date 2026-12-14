// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `out of range hex escape` and no code; this build before the fix read `\\xff` as `U+00FF` and printed `2`"
//
// A `\xNN` escape in a `str` may only name an ASCII byte: rustc caps it at 0x7F
// and refuses anything above, because the escape is a byte and a `str` is not.
// This build read `\xff` as the codepoint `U+00FF` and accepted the program, which
// is the same misreading that corrupted byte strings, on the side where it prints
// plausible text instead of wrong bytes.
// ---
fn main() {
    let s: &str = "\xff";
    println!("{}", s.len());
}
