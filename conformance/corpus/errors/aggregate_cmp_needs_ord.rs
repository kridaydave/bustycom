// kind = "error"
// code = "E0599"
//
// `cmp` is `Ord`'s method, and `Ord` is stricter than the operator: `(f64,)` is
// `PartialOrd` and not `Ord`, so rustc answers `E0599: the method `cmp` exists for
// tuple `(f64,)`, but its trait bounds were not satisfied` while `a < b` on the
// same tuple compiles. The method therefore may not be answered from the operator
// alone — this case is the half that keeps it from accepting a program rustc
// refuses.
// ---
fn main() {
    let a = (1.5f64,);
    let b = (2.5f64,);
    println!("{:?}", a.cmp(&b));
}
