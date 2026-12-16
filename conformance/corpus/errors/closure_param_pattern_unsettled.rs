// kind = "error"
// code = "E0284"
//
// A patterned parameter with no type: `|(a, b)| a + b` that nothing calls. The
// annotation and the expected `Fn(..)` signature are the two places this build
// reads a closure parameter's type from, and with neither the pattern has nothing
// to be checked against. rustc's answer is E0284 — the type must be known before
// the pattern can be read — reported at the parameter, not a mismatch against a
// type nothing named and not the pattern's own bindings as names that do not exist.
// ---
fn main() {
    let combine = |(a, b)| a + b;
    let _ = combine;
    println!("ok");
}
