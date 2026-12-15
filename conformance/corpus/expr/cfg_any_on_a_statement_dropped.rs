// kind = "pass"
// stdout = "9 kept\n"
// exit = 0
//
// A `#[cfg]` on a statement decides whether the statement is written at all, and it is
// written directly rather than through a `cfg_attr` here: `any()` holds nowhere, so the
// first `let` is not compiled — it names a binding that does not exist, which is how a
// build that kept it fails loudly — and the second is compiled as it stands.
//
// This is the direction a lint level must not widen: `allow` is dropped from a statement
// that exists, `cfg` decides whether the statement exists, and neither is the same
// judgement.
// ---
fn main() {
    #[cfg(any())]
    let lo = missing_on_this_host;
    #[cfg(all())]
    let lo = 9u32;
    println!("{} kept", lo);
}
