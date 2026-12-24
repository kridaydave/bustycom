//! The open ends: `Unbounded` answers `true` on the side it leaves open, so a pair
//! of two of them holds every item, and a pair that leaves only its start open
//! holds everything below its end — and refuses the end itself, because that end is
//! `Excluded`. An implementation that answered `true` on every pair would pass the
//! unbounded line and fail the three after it.

use std::ops::{Bound, RangeBounds};

fn main() {
    let all: (Bound<i64>, Bound<i64>) = (Bound::Unbounded, Bound::Unbounded);
    println!("{}", all.contains(&-7i64));
    println!("{}", all.contains(&0i64));
    println!("{}", all.contains(&9000i64));
    let below: (Bound<i64>, Bound<i64>) = (Bound::Unbounded, Bound::Excluded(5i64));
    println!("{}", below.contains(&-7i64));
    println!("{}", below.contains(&4i64));
    println!("{}", below.contains(&5i64));
}
