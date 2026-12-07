// kind = "error"
// code = "E0601"
//
// rustc's own code for a binary crate with no `main`. A coded refusal that agrees
// with rustc is a conformance pass, not a gap.
// ---
fn helper() { println!("x"); }
