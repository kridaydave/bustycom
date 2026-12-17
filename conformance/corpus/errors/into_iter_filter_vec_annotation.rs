// kind = "error"
// code = "E0308"
//
// `filter` is the second shape of the same demand: `a.into_iter().filter(|s| true)`
// answers `Filter<IntoIter<String, 1>, {closure@…}>`, and a `Vec` demanded of it is
// rustc's E0308 at the chain's own span. This build's chain is the `Vec` it walks, so
// the origin call alone (which `errors/into_iter_array_vec_annotation.rs` refuses)
// cannot see it: the adapter is where the position first meets an ellipsis.
// ---
fn main() {
    let a = ["x".to_string()];
    let v: Vec<String> = a.into_iter().filter(|s| true);
    println!("{}", v.len());
}
