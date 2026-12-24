//! An `Excluded` start: the bound itself is outside the pair and one step past it is
//! inside, which is the arm that tells `Excluded` from `Included` on the start side.
//! The end beside it is `Included`, so the pair is asymmetric on purpose — a
//! `contains` that read one variant for both ends prints the wrong answer on two of
//! the four lines.

use std::ops::{Bound, RangeBounds};

fn main() {
    let pair = (Bound::Excluded(1i64), Bound::Included(5i64));
    println!("{}", pair.contains(&1i64));
    println!("{}", pair.contains(&2i64));
    println!("{}", pair.contains(&5i64));
    println!("{}", pair.contains(&6i64));
}
