// kind = "pass"
// stdout = "-3\nfalse\n"
// exit = 0
//
// The two unary operators through impls: `-a` is `Neg::neg(a)` and `!f` is
// `Not::not(f)`. `!` on a `bool` has a builtin meaning, so the case proves the
// dispatch is by type and not by operator — `F` is a struct and its impl answers
// the negation of the flag it holds.
// ---
use core::ops::{Neg, Not};

struct E(i64);

impl Neg for E {
    type Output = E;
    fn neg(self) -> E {
        E(-self.0)
    }
}

struct F(bool);

impl Not for F {
    type Output = F;
    fn not(self) -> F {
        F(!self.0)
    }
}

fn main() {
    let a = E(3);
    println!("{}", (-a).0);
    let f = F(true);
    println!("{}", (!f).0);
}
