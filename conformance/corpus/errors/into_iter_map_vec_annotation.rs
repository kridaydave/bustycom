// kind = "error"
// code = "E0308"
//
// `a.into_iter().map(|s| s)` answers `Map<IntoIter<String, 1>, {closure@…}>` — an
// adapter over an iterator, never a collection — so a `Vec` written where the chain
// stands is rustc's E0308. `errors/into_iter_array_vec_annotation.rs` closed the same
// demand on the bare source call; an adapter is the same class, because the found
// type is the outermost adapter's and the chain this build walks is the `Vec` it
// materialises, so nothing later in the coercion could tell the two apart. The
// correct spelling, `.collect()`, is `arrays/into_iter_adapter_vec_annotation_collect.rs`.
//
// The found type is spelled in full, which is how rustc's own note line writes it
// (`Map<std::array::IntoIter<String, 1>, {closure@file:3:44: 3:47}>`); rustc's inline
// label abbreviates a long parameter list to `_`, which this build does not.
// ---
fn main() {
    let a = ["x".to_string()];
    let v: Vec<String> = a.into_iter().map(|s| s);
    println!("{}", v.len());
}
