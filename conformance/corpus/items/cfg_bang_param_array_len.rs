// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// The same fold in a *parameter's* type rather than a field's: `ty_src` is reached
// from the signature reader as well as the field reader, and a plumb that carried
// the `CfgSet` into one and not the other would leave this case refusing while
// `items/cfg_bang_in_field_array_len_refused.rs` passed. The length is three so
// that a build folding the invocation to `true` — the arm the false predicate does
// not take — asks for `[u8; 0]` and refuses the call's argument.
// ---
fn width(value: [u8; if cfg!(any()) { 0 } else { 3 }]) -> usize {
    value.len()
}

fn main() {
    println!("{}", width([4, 5, 6]));
}
