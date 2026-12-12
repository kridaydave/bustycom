// kind = "pass"
// stdout = "9\n"
// exit = 0
// ---
//
// A projection-backed type alias, imported and used with a concrete argument:
// `FirstOf<T> = <T as Pair>::First` is `i64` for `(i64, i64)`. The import binds in
// the type namespace and the alias expands to the settled binding.
mod m {
    pub trait Pair {
        type First;
    }
    impl Pair for (i64, i64) {
        type First = i64;
    }
    pub type FirstOf<T> = <T as Pair>::First;
}
use m::FirstOf;
fn g(x: FirstOf<(i64, i64)>) -> i64 {
    x
}
fn main() {
    println!("{}", g(9i64));
}
