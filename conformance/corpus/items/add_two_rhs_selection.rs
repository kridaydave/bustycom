// kind = "pass"
// stdout = "3\n102\n18\n1602\n"
// exit = 0
//
// One type, two operator impls that differ only in their trait argument:
// `impl Add<u8> for M` beside `impl Add<i64> for M`. rustc's `Add<Rhs>` is generic
// in the right operand, so both are legal and the *operand's* type picks between
// them — `1 + 2u8` is the `u8` impl (3) and `1 + 2i64` the `i64` one (102, which
// multiplies by a hundred so a wrong pick cannot print the right number).
//
// Reading the receiver alone answers whichever impl was declared first for every
// operand: the second one is then checked against the wrong parameter and refused
// as `E0308` on a program rustc compiles. `N` is the same pair in the opposite
// declaration order, so a build that answered by order rather than by operand
// would pass one type and fail the other.
// ---
use core::ops::{Add, Mul};

struct M {
    v: i64,
}

impl Add<u8> for M {
    type Output = i64;
    fn add(self, r: u8) -> i64 {
        self.v + r as i64
    }
}

impl Add<i64> for M {
    type Output = i64;
    fn add(self, r: i64) -> i64 {
        self.v * 100 + r
    }
}

struct N {
    v: i64,
}

impl Mul<i64> for N {
    type Output = i64;
    fn mul(self, r: i64) -> i64 {
        self.v * 100 + r
    }
}

impl Mul<u8> for N {
    type Output = i64;
    fn mul(self, r: u8) -> i64 {
        self.v + r as i64
    }
}

fn main() {
    println!("{}", M { v: 1 } + 2u8);
    println!("{}", M { v: 1 } + 2i64);
    println!("{}", N { v: 16 } * 2u8);
    println!("{}", N { v: 16 } * 2i64);
}
