// kind = "error"
// code = "E0308"
//
// `fmt::Result` and a user enum with the same shape are different types: a
// `Kindred::Ok(())` is not a `fmt::Result`, so returning one where the other is
// declared is `E0308`. A `std::io::Result` is distinct for the same reason — its
// own `DefId` — which is the rule that keeps one compiler's `Result` from
// satisfying the other's.
// ---
use core::fmt;

enum Kindred {
    Ok(()),
    Err(()),
}

fn wrong() -> fmt::Result {
    Kindred::Ok(())
}

fn main() {
    println!("x");
}
