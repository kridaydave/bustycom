//! The traits rustc's prelude names are in scope in every module, so their
//! methods are callable with no `use`: `a.lt(&b)`, `a.le(&b)`, `a.gt(&b)` and
//! `a.ge(&b)` come from `PartialOrd`, which no line of this program imports.
//!
//! The negative half is `refusals/trait_not_in_scope.rs`: `Hasher::finish` is not
//! in the prelude, so calling it without importing `std::hash::Hasher` is `E0599`
//! here and under rustc's own run.

#[derive(PartialEq, PartialOrd)]
struct P {
    v: u64,
}

fn main() {
    let a = P { v: 1 };
    let b = P { v: 2 };
    println!("{} {} {} {}", a.lt(&b), a.le(&b), a.gt(&b), a.ge(&b));
    println!("{} {}", b.lt(&a), b.ge(&a));
    println!("{} {}", a.le(&a), a.ge(&a));
}
