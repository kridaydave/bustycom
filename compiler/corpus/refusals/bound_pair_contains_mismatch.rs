// A `contains` on a pair of `i64` bounds asked about a `&str`: the item is the
// pair's own `T`, so the argument is a `&i64` and rustc refuses it at the argument.
// The direction that must not become permissive with the pair's impl.
use std::ops::{Bound, RangeBounds};

fn main() {
    let pair = (Bound::Included(1i64), Bound::Excluded(5i64));
    println!("{}", pair.contains(&"three"));
}
