// kind = "pass"
// stdout = "3 3\n"
// exit = 0
//
// rustc's `std::ops` is a re-export of `core::ops`, and the range surface lives
// there. Without the re-export `std::ops::Range` resolved to a floor module with
// nothing in it while `core::ops::Range` worked — a wall whose shape a crate cannot
// see, which is how `serde_core` met it (`Bound` through `std::ops`).
// ---
use std::ops::{Bound, Range, RangeBounds};

fn span<T>(r: &Range<T>) -> u8 {
    match r.start_bound() {
        Bound::Included(_) => 3,
        Bound::Excluded(_) => 2,
        Bound::Unbounded => 1,
    }
}

fn main() {
    let r: Range<u8> = Range { start: 1, end: 4 };
    println!("{} {}", r.end - r.start, span(&r));
}
