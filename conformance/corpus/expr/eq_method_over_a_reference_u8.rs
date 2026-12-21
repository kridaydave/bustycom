// kind = "pass"
// stdout = "false true\n"
// exit = 0
//
// The method spelling of the same call: `a.eq(&b)` is `a == b`, and this build has no
// row for `impl PartialEq for u8`, so the lookup reported the name missing on a type
// rustc has it for. Written here as a caller writes it, beside the qualified spelling
// the rule was found from — the two are one mechanism and must not answer differently.
// ---
fn main() {
    println!("{} {}", (1u8).eq(&2u8), (1u8).eq(&1u8));
}
