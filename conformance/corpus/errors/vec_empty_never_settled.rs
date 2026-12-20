// kind = "error"
// code = "E0282"
// ---
//
// The `vec![]` refusal, narrowed rather than retired. An empty `vec![]` whose
// element a later use names compiles (`vec/vec_empty_from_later_use.rs`); one that
// nothing names is still rustc's `E0282`, and `len()` is a use but not a name: it
// reads the length, not the slot, so the element is left open exactly as
// `errors/vec_new_never_constrained.rs` leaves a `Vec::new()`'s.
//
// This is the case that fails if later-use inference is read as "any later use
// settles the element": a rule that took `len()` as the source would compile this
// and print `0` where rustc refuses it.
// ---
fn main() {
    let v = vec![];
    println!("{}", v.len());
}
