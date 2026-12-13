// kind = "pass"
// stdout = "AAAA y 1\n"
// exit = 0
//
// `std::borrow::ToOwned`: rustc declares the trait in `alloc::borrow` and
// re-exports it here, and the import is the wall serde_core reached at
// `de/impls.rs:1982` (`T: ?Sized + ToOwned`). The two impls this build writes are
// the ones a text surface needs: `str` owns a `String`, and a `String` owns itself.
//
// The owned copy is read **after** the source's scope has ended and its buffer has
// been handed back to the allocator for another `String` to take, so a `to_owned`
// that answered a view of its receiver would print the reused buffer instead of
// `AAAA` — or crash. A `to_owned` that copied cannot notice either.
// ---
use std::borrow::ToOwned;

fn main() {
    let s: String = String::from("y");
    let owned: String = {
        let source: String = String::from("AAAA");
        source.to_owned()
    };
    let mut reused = 0;
    while reused < 30 {
        let stolen: String = String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let _ = stolen.len();
        reused += 1;
    }
    println!("{} {} {}", owned, s.to_owned(), s.len());
}
