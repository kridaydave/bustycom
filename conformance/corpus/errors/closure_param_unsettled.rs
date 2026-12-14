// kind = "error"
// code = "E0282"
//
// The other half of the inference: a parameter nothing settles is still rustc's
// missing annotation, reported at the parameter and naming it. `|x| x` does not use
// `x` in any way that gives it a type, and nothing calls the closure, so there is
// nothing to infer from — the open variable may never fall back to a guessed type,
// which is the failure mode this half of the unit exists to prevent.
// ---
fn main() {
    let identity = |x| x;
    let _ = identity;
    println!("ok");
}
