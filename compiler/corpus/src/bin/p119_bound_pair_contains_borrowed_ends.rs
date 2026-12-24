//! A pair whose endpoints are *already* references — `(Bound<&i64>, Bound<&i64>)` —
//! which is rustc's `impl<T: ?Sized> RangeBounds<T> for (Bound<&T>, Bound<&T>)`. The
//! payload the trait is implemented at is the pointee, so `contains(&3i64)` answers
//! over `i64` and not over `&i64`; a pair written the other way, at
//! `RangeBounds<&T>`, would ask for `&i64: PartialOrd<i64>` and refuse.
//!
//! The receiver therefore has two impls at two trait arguments, and the argument
//! picks: the pointee is what settles which one answered.

use std::ops::{Bound, RangeBounds};

fn main() {
    let low = 1i64;
    let high = 5i64;
    let pair: (Bound<&i64>, Bound<&i64>) = (Bound::Included(&low), Bound::Excluded(&high));
    println!("{}", pair.contains(&3i64));
    println!("{}", pair.contains(&1i64));
    println!("{}", pair.contains(&5i64));
    println!("{}", pair.contains(&9i64));
}
