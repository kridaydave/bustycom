// kind = "pass"
// stdout = "9\n"
// exit = 0
// ---
//
// A projection written with a settled self type, `< (i64, i64) as Pair>::First`,
// is that binding at the call. This is the shape that used to read as an open
// projection over a closed tuple and fail with E0308 at the argument.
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
    println!("{}", g(9i64));
}
