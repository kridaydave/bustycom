// kind = "error"
// code = "E0283"
//
// A `Default::default()` binding that nothing ever uses has no `Self` at all, and
// the refusal names the call's own line. Reading the call at its statement without
// asking for an annotation would answer *some* default — the failure this guards is
// a rule that accepts every `Default::default()`, which compiles programs rustc
// refuses.
//
// rustc's code for this shape is `E0790` ("cannot call associated function on trait
// without specifying the corresponding `impl` type"), which this build reports for a
// trait's associated function *named* as a value (`Maker::make`, pinned by
// `compiler/corpus/refusals/trait_assoc_fn_by_path.rs`) and not for one called with
// no expected type; the sentence here is the same one the statement check gives the
// same call written where no binding can carry the variable. Both refuse the
// program, and the code is the one this build's table carries for "nothing settles
// `Self`".
// ---
fn main() {
    let unused = Default::default();
    println!("done");
}
