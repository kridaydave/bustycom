// kind = "error"
// code = "E0308"
// ---
//
// The argument does not have the settled binding: `(i64, i64)::First` is `i64`,
// and a `bool` argument is refused, not accepted through the projection.
trait Pair {
    type First;
}
impl Pair for (i64, i64) {
    type First = i64;
}
fn g(x: <(i64, i64) as Pair>::First) -> i64 {
    x
}
fn main() {
    let b: bool = true;
    println!("{}", g(b));
}
