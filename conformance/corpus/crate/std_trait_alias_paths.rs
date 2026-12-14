// kind = "pass"
// stdout = "3 true\n"
// exit = 0
//
// The thirty-one `std::…` spellings of the traits the floor synthesises, in one
// crate: `std::ops` (the whole operator set, `Deref`/`DerefMut` and `Drop`),
// `std::cmp`, `std::marker::Copy` and `std::iter::FromIterator`. Every one of them
// answered at `core::…` and was refused at `std::…` — "`core::ops` ships as a
// module and `Add` is not built in it yet" — because the row was bound into the
// module the path walks through, and `std::ops` is the floor's own
// `pub use crate::core::ops;`: on the round the import was materialised that alias
// did not exist yet, so the row was never bound and the import had nothing to find.
// One item with two spellings is one item; a crate that spells it the way serde
// does must not be told the compiler has not built it.
//
// Two of the rows are then reached by name, so a binding that answered the `use`
// without answering a call cannot pass this: `Add::add` and `PartialEq::eq`, the
// second on the `S` this crate declares.
// ---
use std::cmp::{Eq, Ord, PartialEq, PartialOrd};
use std::iter::FromIterator;
use std::marker::Copy;
use std::ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Deref, DerefMut, Div, DivAssign,
    Drop, Mul, MulAssign, Neg, Not, Rem, RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub, SubAssign,
};

#[derive(Copy, Clone)]
struct S(u8);

impl PartialEq for S {
    fn eq(&self, other: &S) -> bool {
        self.0 == other.0
    }
}

impl Eq for S {}

impl Add for S {
    type Output = S;
    fn add(self, rhs: S) -> S {
        S(self.0 + rhs.0)
    }
}

fn main() {
    let a = S(1);
    let b = S(2);
    let c = S(1);
    let sum = Add::add(a, b);
    let same = PartialEq::eq(&a, &c);
    println!("{} {}", sum.0, same);
}
