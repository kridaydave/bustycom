//! `Bound::<&T>::cloned` over a payload that is `Clone` and not `Copy` — a struct
//! holding a `String`. The bound is `Clone`, not `Copy`, which is the whole reason
//! this row is not `Iterator::cloned`'s rule; the copy is independent, so mutating
//! the original after the clone prints the old text beside the new one.
//!
//! clap_builder reaches this on every `range(..)` call (`value_parser.rs:1339`),
//! building a `Bound<i64>` it keeps past the caller's borrow; the `String` here is
//! the payload nothing in the corpus had, and a `cloned` that copied the pointer
//! would print the mutation twice.

use std::ops::Bound;

#[derive(Clone)]
struct Tag(String);

fn main() {
    let mut original = Tag(String::from("before"));
    let owned = Bound::Included(&original).cloned();
    original.0.push_str("-mutated");
    match owned {
        Bound::Included(tag) => println!("owned {}", tag.0),
        Bound::Excluded(tag) => println!("excluded {}", tag.0),
        Bound::Unbounded => println!("unbounded"),
    }
    println!("original {}", original.0);
}
