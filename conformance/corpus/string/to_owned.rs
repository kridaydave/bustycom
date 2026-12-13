// kind = "pass"
// stdout = "x y 1\n"
// exit = 0
//
// `std::borrow::ToOwned`: rustc declares the trait in `alloc::borrow` and
// re-exports it here, and the import is the wall serde_core reached at
// `de/impls.rs:1982` (`T: ?Sized + ToOwned`). The two impls this build writes are
// the ones a text surface needs: `str` owns a `String`, and a `String` owns itself
// by copy. A slice's `impl<T> ToOwned for [T]` is refused by name in this build —
// a `&self` receiver on a generic slice — so no case here claims it.
// ---
use std::borrow::ToOwned;

fn main() {
    let s: String = String::from("x");
    let owned: String = s.to_owned();
    println!("{} {} {}", owned, "y".to_owned(), s.len());
}
