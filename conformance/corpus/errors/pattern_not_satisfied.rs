// kind = "error"
// code = "E0277"
//
// A type the pattern position cannot take is refused by the bound rustc poses —
// `P: Pattern` is not implemented for an `{integer}` — and the code a build
// system reads is `E0277`. It was `E0308` here, because the coercion to `&str`
// refused first and named its own mismatch instead of the missing impl. The
// coercion is now probed, so a type this build already accepts as a pattern is
// unaffected and every shape outside that set answers rustc's code.
//
// ---
fn main() {
    let s = "abc";
    let n = 1;
    println!("{}", s.starts_with(n));
}
