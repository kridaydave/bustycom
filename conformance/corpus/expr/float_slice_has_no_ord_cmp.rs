// kind = "error"
// code = "E0599"
//
// A slice of floats is `PartialOrd` and not `Ord` — the element is not — so `cmp`
// on `&[f64]` is `E0599` in rustc even though `partial_cmp` on the same pair is
// answered. The pair of rows is the whole rule: the method a slice has is the one
// its element has.
// ---
fn main() {
    let a: [f64; 1] = [1.0];
    let b: [f64; 1] = [2.0];
    println!("{:?}", (&a[..]).cmp(&b[..]));
}
