// kind = "error"
// code = "E0107"
// ---
//
// A generic alias imported and used without its argument is the wrong number of
// generic arguments, not an accepted type.
mod m {
    pub type P<T> = (T, T);
}
use m::P;
fn g(_: P) {}
fn main() {}
