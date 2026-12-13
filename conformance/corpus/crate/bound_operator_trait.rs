// kind = "pass"
// stdout = "3 6 true 3\n"
// exit = 0
//
// An operator trait named in a bound, in every position a generic wrapper writes it --
// a parameter list, a where clause, a supertrait list, and a sibling that is not an
// operator (`PartialOrd`). The trait is synthesised at its first use, and an impl head
// used to be the only position that materialised it, so a generic wrapper carrying a
// `core::ops::Add` bound refused that bound with `E0405 cannot find trait
// core::ops::Add in this scope` while the identical path resolved in the `for` clause
// one line below it -- the shape every arithmetic wrapper in the ecosystem writes.
// A supertrait walked its own lookup and refused the same way.
//
// The supertrait row also pins the other half. An `impl core::ops::Add for Count` has
// to record the instantiation the trait's `Rhs` default fills in -- with the
// header left argument-less, a supertrait naming `Add` refused the very impl that
// implements it, `the trait bound Count: Add is not satisfied` against an impl three
// lines up.
// ---
use core::cmp::PartialOrd;

struct Sum<T>(T);

impl<T: core::ops::Add<Output = T>> core::ops::Add for Sum<T> {
    type Output = Sum<T>;
    fn add(self, other: Sum<T>) -> Sum<T> {
        Sum(self.0 + other.0)
    }
}

struct Diff<T>(T);

impl<T> core::ops::Sub for Diff<T>
where
    T: core::ops::Sub<Output = T>,
{
    type Output = Diff<T>;
    fn sub(self, other: Diff<T>) -> Diff<T> {
        Diff(self.0 - other.0)
    }
}

trait Countable: core::ops::Add<Output = Self> + Sized {
    fn total(&self) -> i64;
}

struct Count(i64);

impl core::ops::Add for Count {
    type Output = Count;
    fn add(self, other: Count) -> Count {
        Count(self.0 + other.0)
    }
}

impl Countable for Count {
    fn total(&self) -> i64 {
        self.0
    }
}

fn smaller<T: PartialOrd>(a: T, b: T) -> bool {
    a < b
}

fn main() {
    let sum = Sum(1i64) + Sum(2i64);
    let diff = Diff(10i64) - Diff(4i64);
    let counted = (Count(1) + Count(2)).total();
    println!("{} {} {} {}", sum.0, diff.0, smaller(1u8, 2u8), counted);
}
