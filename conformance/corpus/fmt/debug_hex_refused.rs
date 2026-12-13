// kind = "refuse"
// code = "BUSTY002"
// stdout = "'a'\n"
// exit = 0
//
// `{:x?}` on a `char`: the hex hint is `Debug` with a radix, and this build has no
// `Debug` for a `char` at all — the refusal names that, which is the honest code for
// a valid program. The row exists because the checker's trait table once answered
// `E0277` here, the code a build system reads as "your program is invalid".
//
// The float and the `bool` that used to sit in this file now print byte-identically
// to rustc (a radix is not a rendering for either, so `{:x?}` is their `Debug`), and
// `conformance/corpus/fmt/debug_hex_hint.rs` pins them as a pass instead.
// ---
fn main() {
    println!("{:x?}", 'a');
}
