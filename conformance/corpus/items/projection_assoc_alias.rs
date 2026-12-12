// kind = "pass"
// stdout = "9\n"
// exit = 0
// ---
//
// A projection-backed type alias used by qualified path with a concrete argument:
// `FirstOf<T> = <T as Pair>::First` is `i64` for `(i64, i64)`. A bare alias *import*
// is still refused (BUSTY002) — this is the qualified path the projection normalise
// reaches.
mod m {
    pub trait Pair {
        type First;
    }
    impl Pair for (i64, i64) {
        type First = i64;
    }
    pub type FirstOf<T> = <T as Pair>::First;
}
fn g(x: m::FirstOf<(i64, i64)>) -> i64 {
    x
}
fn main() {
    println!("{}", g(9i64));
}
