//! The same pair read through `contains` with the item behind a **binding** —
//! `pair.contains(&three)` — which is the spelling clap writes: its argument is a
//! `&i64` the call site already holds, not a literal. The trait's own `U` is settled
//! from the reference's pointee, and a pair answering the item at both ends is what
//! makes `3` inside and `9` outside.

use std::ops::{Bound, RangeBounds};

fn main() {
    let pair = (Bound::Included(1i64), Bound::Excluded(5i64));
    let three = 3i64;
    let nine = 9i64;
    println!("{}", pair.contains(&three));
    println!("{}", pair.contains(&nine));
}
