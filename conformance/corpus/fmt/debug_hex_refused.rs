// kind = "pass"
// stdout = "'a'\n"
// exit = 0
//
// `{:x?}` on a `char`: the hex hint is `Debug` with a radix, and `Debug for char`
// ignores the hint the way it ignores every flag — rustc writes `'a'`. This used
// to be a refusal because the build had no `Debug` for a `char` at all, and the
// row earned its keep once: the checker's trait table answered `E0277` here, the
// code a build system reads as "your program is invalid". The case kept its path
// from the refusal it used to be, because a corpus case is compared as a path.
//
// The float and the `bool` that used to sit in this file print byte-identically to
// rustc too (a radix is not a rendering for either, so `{:x?}` is their `Debug`),
// and `conformance/corpus/fmt/debug_hex_hint.rs` pins them as a pass instead.
// ---
fn main() {
    println!("{:x?}", 'a');
}
