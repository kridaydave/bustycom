// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `unicode escape in byte string` and no code; this build before the fix read it as `U+00FF` and printed `[195, 191]`"
//
// A `\u{…}` escape names a codepoint, and a byte string holds bytes, so rustc
// refuses the spelling outright instead of narrowing or truncating it. This build
// accepted it and wrote the codepoint's UTF-8 — the accepting half of the same
// decoder that corrupted `\xNN`, and the reason the two literal kinds no longer
// share one.
// ---
fn main() {
    let lit: &[u8] = b"\u{ff}";
    println!("{:?}", lit);
}
