// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `non-ASCII character in byte literal` and no code; this build before the fix read the character's UTF-8 first byte and printed `195`"
//
// A byte literal holds one byte, so a non-ASCII character has no byte to be: rustc
// refuses the literal rather than taking the leading byte of the character's
// UTF-8. This build took exactly that leading byte and accepted the program, which
// is a wrong value with no diagnostic rather than a refusal.
// ---
fn main() {
    let b = b'é';
    println!("{}", b);
}
