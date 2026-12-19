// kind = "error"
// code = "E0599"
//
// A float is `PartialOrd` and not `Ord`, so rustc has no `f64::cmp` either — its
// `E0599`, and the control for the widening that gave a float `partial_cmp`: an
// arm that answered from `<` and `>` alone would compile this and print an
// ordering rustc denies the type.
// ---
fn main() {
    println!("{:?}", 1.0f64.cmp(&2.0));
}
