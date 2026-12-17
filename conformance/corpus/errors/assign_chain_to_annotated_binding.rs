// kind = "error"
// code = "E0308"
//
// The other side of `expr/assign_chain_to_inferred_binding.rs`, and the reason the
// distinction is a written type rather than "an assignment": when the binding's own
// `let` *did* write the collection, the assignment demands it, and a chain is not one
// — rustc's `E0308`, with the annotation as its source point. `v` holds a `Vec`,
// `a.into_iter().map(|s| s)` holds a `Map<IntoIter<String, 1>, {closure@…}>`, and
// rustc never gathers one implicitly.
//
// The inferred spelling is the pass row: there the assignment's expected type is
// this build's own materialised `Vec`, not anything the program wrote, and reading
// it as a demand refused a program rustc runs.
// ---
fn main() {
    let mut v: Vec<String> = vec![String::from("a")];
    let a = ["x".to_string()];
    v = a.into_iter().map(|s| s);
    println!("{}", v.len());
}
