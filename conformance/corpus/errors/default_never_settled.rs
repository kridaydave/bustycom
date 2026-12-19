// kind = "error"
// code = "E0790"
//
// A `Default::default()` binding that nothing ever uses has no `Self` at all, and
// the refusal names the call's own line. Reading the call at its statement without
// asking for an annotation would answer *some* default — the failure this guards is
// a rule that accepts every `Default::default()`, which compiles programs rustc
// refuses.
//
// The code and the sentence are rustc's own for this shape: a trait's associated
// function called with no `Self` anywhere is `E0790`, "cannot call associated
// function on trait without specifying the corresponding `impl` type", and this build
// reports the same pair where the binding has nothing to name it — which is also the
// pair it reports for the name *used as a value* (`Maker::make`, pinned by
// `compiler/corpus/refusals/trait_assoc_fn_by_path.rs`).
// ---
fn main() {
    let unused = Default::default();
    println!("done");
}
