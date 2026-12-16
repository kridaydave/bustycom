// kind = "error"
// code = "E0604"
// ---
//
// A `char` is entered from one integer width and no other. `u8 as char` is total
// (`byte_as_char_sweep.rs`), and every wider or signed integer is rustc's E0604
// with the sentence naming the type it would have taken — `only `u8` can be cast
// as `char`, not `u32`` — and a program that wants a scalar out of a `u32` is
// pointed at `char::from_u32`, which is the checked conversion this cast is not.
//
// The two are separate diagnostics in rustc (E0604 against E0605's non-primitive
// cast), so a build that collapsed them into one would answer a build system with
// the wrong class: `proc-macro2`'s `byte as char` is a legal cast this build had to
// learn, and a `u32` beside it is the refusal that stays.
fn main() {
    let value: u32 = 0x41;
    let c = value as char;
    println!("{}", c);
}
