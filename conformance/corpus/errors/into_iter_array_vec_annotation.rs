// kind = "error"
// code = "E0308"
//
// `a.into_iter()` over an array answers `IntoIter<String, 2>` under edition 2024 —
// an iterator, never a collection — so a `Vec` written where the call stands is
// rustc's E0308. This build materialises every chain into the `Vec` it walks, so
// the annotation used to compile into an implicit `.collect()` rustc never
// performs: a silent acceptance, where nothing fails and a program ported from
// real code gets a build that says yes where rustc says no. The correct spelling,
// `a.into_iter().collect()`, is `arrays/into_iter_array_vec_annotation_collect.rs`.
//
// Under 2015 and 2018 rustc resolves `a.into_iter()` through `&[T; N]` instead and
// names `Iter<'_, String>`; it refuses there too, so the refusal is not a 2024-only
// demand. This build's array `into_iter()` is the 2024 by-value one under every
// edition flag, which is why the sentence it prints names `IntoIter` there as well.
// ---
fn main() {
    let a = ["x".to_string(), "y".to_string()];
    let v: Vec<String> = a.into_iter();
    println!("{}", v.len());
}
