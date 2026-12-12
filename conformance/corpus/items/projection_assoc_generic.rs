// kind = "pass"
// stdout = "9\n"
// exit = 0
// ---
//
// An associated type read through a generic parameter is normalised at the call:
// `T::First` for `T = (i64, i64)` is `i64`, so `g(9i64)` type-checks and the value
// travels back out unchanged.
trait Pair {
    type First;
}
impl Pair for (i64, i64) {
    type First = i64;
}
fn g<T: Pair>(x: T::First) -> T::First {
    x
}
fn main() {
    println!("{}", g::<(i64, i64)>(9i64));
}
