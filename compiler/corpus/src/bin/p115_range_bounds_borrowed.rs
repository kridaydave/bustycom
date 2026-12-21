//! `RangeInclusive<&T>: RangeBounds<T>` — bounds built from a caller's own
//! bindings (`&low..=&high`), which is how a parser is handed a range it did not
//! build. The owned endpoints keep answering through the general impls.

use std::ops::{Bound, RangeBounds};

fn started<R: RangeBounds<i64>>(range: &R) -> bool {
    match range.start_bound() {
        Bound::Included(_) => true,
        Bound::Excluded(_) => true,
        Bound::Unbounded => false,
    }
}

fn ended<R: RangeBounds<i64>>(range: &R) -> bool {
    match range.end_bound() {
        Bound::Included(_) => true,
        Bound::Excluded(_) => true,
        Bound::Unbounded => false,
    }
}

fn first_endpoint<R: RangeBounds<i64>>(range: &R) -> i64 {
    match range.start_bound() {
        Bound::Included(value) => *value,
        Bound::Excluded(value) => *value + 1,
        Bound::Unbounded => -1,
    }
}

fn last_endpoint<R: RangeBounds<i64>>(range: &R) -> i64 {
    match range.end_bound() {
        Bound::Included(value) => *value,
        Bound::Excluded(value) => *value - 1,
        Bound::Unbounded => -1,
    }
}

fn main() {
    let low = 2i64;
    let high = 9i64;
    let borrowed = &low..=&high;
    println!("borrowed {} {} {} {}", started(&borrowed), ended(&borrowed), first_endpoint(&borrowed), last_endpoint(&borrowed));

    // The impls over owned endpoints are unchanged.
    let closed = 3i64..=7i64;
    println!("closed {} {} {}", started(&closed), first_endpoint(&closed), last_endpoint(&closed));
    let half_open = 1i64..5i64;
    println!("half {} {}", ended(&half_open), last_endpoint(&half_open));
    let from = 4i64..;
    println!("from {} {}", started(&from), ended(&from));
    let to = ..8i64;
    println!("to {} {}", started(&to), last_endpoint(&to));
    let all = ..;
    println!("all {} {}", started(&all), ended(&all));
}
