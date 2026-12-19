// kind = "pass"
// stdout = "true true false false false true\nfalse true false true true false\nfalse false true true false true\n"
// exit = 0
//
// `core::cmp::Ordering`'s six predicates: `is_lt`, `is_le`, `is_gt`, `is_ge`,
// `is_eq` and `is_ne`, one row over each of the three variants. They were
// `E0599 no method named is_lt` — the type carried its variants and its
// derivations and no inherent impl, so a crate that compares an ordering by name
// refused where `o == Ordering::Less` compiled: a missing row rather than a
// missing mechanism.
//
// Expected text was taken from rustc 1.99.0 running the same program.
// ---
use std::cmp::Ordering;

fn row(o: Ordering) {
    println!("{} {} {} {} {} {}", o.is_lt(), o.is_le(), o.is_gt(), o.is_ge(), o.is_eq(), o.is_ne());
}

fn main() {
    row(Ordering::Less);
    row(Ordering::Equal);
    row(Ordering::Greater);
}
