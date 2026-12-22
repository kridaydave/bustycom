//! `(Bound<T>, Bound<T>): RangeBounds<T>` — the pair of bounds a caller who was
//! handed two ends rather than a range writes, and `contains` on it. The item is
//! the payload's own type: an `Included` end is `<=`, an `Excluded` end is `<`, so
//! the excluded end itself answers `false` and one step inside answers `true`.
//!
//! clap_builder's `RangedI64ValueParser` asks exactly this of the
//! `(Bound<i64>, Bound<i64>)` it holds (`value_parser.rs:1333`), once per
//! instantiation, which is why the wall was two rows and twenty-four refusals.

use std::ops::{Bound, RangeBounds};

fn main() {
    let pair = (Bound::Included(1i64), Bound::Excluded(5i64));
    println!("{}", pair.contains(&3i64));
    println!("{}", pair.contains(&1i64));
    println!("{}", pair.contains(&5i64));
    println!("{}", pair.contains(&0i64));
    println!("{}", pair.contains(&9i64));
}
