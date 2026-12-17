// kind = "error"
// code = "E0308"
//
// `rev` carries no closure and still answers an iterator: `a.into_iter().rev()` is
// `Rev<IntoIter<String, 1>>`, so a `Vec` demanded of it is rustc's E0308. The demand
// has nothing to do with the adapter's argument — it is the annotation against the
// chain — which is why the refusal reads the chain's own spelled type rather than
// anything a step was written with.
// ---
fn main() {
    let a = ["x".to_string()];
    let v: Vec<String> = a.into_iter().rev();
    println!("{}", v.len());
}
