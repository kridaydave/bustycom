// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0308"]
//
// The neighbour of `expr/option_and_then_answers_a_reference.rs`, and the reason
// that arm's change is a narrowing rather than a retirement: `and_then`'s
// function must answer an `Option`, and one that answers a bare value is rustc's
// E0308. The refusal that names the answer — "whose function answers `usize` (not
// an `Option`)" — is still here for this shape; what it no longer does is call a
// `Option<&T>` answer not an `Option`.
// ---
fn main() {
    let o: Option<usize> = Some(3);
    let v = o.and_then(|x| x + 1);
    println!("{:?}", v);
}
