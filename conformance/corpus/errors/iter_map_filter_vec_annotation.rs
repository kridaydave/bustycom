// kind = "error"
// code = "E0308"
//
// Two adapters deep, the found type is still the outermost one and the chain's own
// spelling is the only thing that can name it: `a.into_iter().map(..).filter(..)` is
// `Filter<Map<IntoIter<u32, 2>, {closure@…}>, {closure@…}>`, and a `Vec` demanded of
// it is rustc's E0308. This is the case that keeps the rule general rather than a
// table of adapter names: every adapter wraps the type below it, so the next one to
// arrive is named by the same walk that names these two.
// ---
fn main() {
    let a = [1u32, 2];
    let v: Vec<u32> = a.into_iter().map(|x| x).filter(|x| *x > 1);
    println!("{:?}", v);
}
