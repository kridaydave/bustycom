//! `Bound::<&T>::cloned` over a `Copy` payload: the bound is copied out, and the
//! original local is written afterwards so the print shows the copy kept `7` while
//! the source moved to `99`. A `cloned` that handed back the same borrow would print
//! `99` twice; one that read the unmutated slot would pass the first line and fail
//! the second.
//!
//! The variant is read back through a `match`, because the point is the payload and
//! not the tag: `Excluded` and `Unbounded` are asserted beside it.

use std::ops::Bound;

fn main() {
    let mut x = 7i64;
    let included = Bound::Included(&x);
    let owned = included.cloned();
    x = 99;
    match owned {
        Bound::Included(value) => println!("included {}", value),
        Bound::Excluded(value) => println!("excluded {}", value),
        Bound::Unbounded => println!("unbounded"),
    }
    println!("source {}", x);

    let y = 4i64;
    match Bound::Excluded(&y).cloned() {
        Bound::Included(value) => println!("included {}", value),
        Bound::Excluded(value) => println!("excluded {}", value),
        Bound::Unbounded => println!("unbounded"),
    }
    let open: Bound<&i64> = Bound::Unbounded;
    match open.cloned() {
        Bound::Included(value) => println!("included {}", value),
        Bound::Excluded(value) => println!("excluded {}", value),
        Bound::Unbounded => println!("unbounded"),
    }
}
