// kind = "error"
// code = "E0277"
//
// The compound trait at two right-hand types and an operand that names neither:
// rustc falls the literal back to `i32`, finds no `AddAssign<i32>` and reports
// `cannot add-assign i32 to M`. Reading the receiver alone would answer the first
// declared impl and settle the literal on its parameter, so a program rustc refuses
// would compile.
// ---
use core::ops::AddAssign;

struct M {
    v: i64,
}

impl AddAssign<u8> for M {
    fn add_assign(&mut self, r: u8) {
        self.v += r as i64;
    }
}

impl AddAssign<i64> for M {
    fn add_assign(&mut self, r: i64) {
        self.v += r * 100;
    }
}

fn main() {
    let mut m = M { v: 1 };
    m += 2;
}
