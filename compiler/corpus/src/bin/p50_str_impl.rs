//! A trait implemented for `str`, the unsized receiver rustc calls `&self` on a
//! two-word view: `&str` *is* the pointer and length, so the body's `self` is the
//! value the caller already holds.
//!
//! Three things this program proves: a method on `str` prints what its body
//! computed instead of dropping every statement after the call, one such method
//! reaches another (`self.sides()`), and `Hash for str` reaches a `&str` through
//! the same impl — equal values hash equal and a changed character changes the
//! hash. No digest is printed: the sink is FNV-1a here and SipHash-1-3 with a
//! per-process seed there.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

trait Shape {
    fn sides(&self) -> u64;
    fn label(&self) -> u64;
}

impl Shape for str {
    fn sides(&self) -> u64 {
        self.len() as u64
    }

    fn label(&self) -> u64 {
        self.sides() * 2
    }
}

fn main() {
    let name = "abcd";
    println!("{} {}", name.sides(), name.label());
    println!("{} {}", "".sides(), "".label());

    let owned = String::from("xy");
    println!("{} {}", owned.as_str().sides(), owned.as_str().label());

    let mut first = DefaultHasher::new();
    "abc".hash(&mut first);
    let mut second = DefaultHasher::new();
    "abc".hash(&mut second);
    let mut changed = DefaultHasher::new();
    "abd".hash(&mut changed);
    println!("{} {}", first.finish() == second.finish(), first.finish() == changed.finish());
}
