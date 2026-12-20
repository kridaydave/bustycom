// kind = "error"
// code = "E0282"
//
// A hole with nothing to infer it from is still refused, and refused as rustc
// refuses it: `Vec<_>` names the collection and leaves the element to the
// initialiser, and `Vec::new()` has no element of its own to give, so nothing in
// the statement settles the variable the hole opened. `let r: Option<_> = None;`
// is the same program one container over.
//
// This is the negative half of `expr/a_hole_in_a_let_annotation.rs`: a position
// that infers must not *invent* — a hole is a request for a type, never a licence
// to fall back on one. rustc's E0282 is the code because a body left with an open
// variable is exactly what it names.
// ---
fn main() {
    let v: Vec<_> = Vec::new();
    println!("{v:?}");
}
