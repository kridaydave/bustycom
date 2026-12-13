// kind = "pass"
// stdout = "100\n"
// exit = 0
//
// `E` implements `BitOrAssign` and nothing else, and the compound bit-or is that
// trait's method: rustc prints 100, which is what the impl writes, and a build that
// lowered the compound form to `BitOr` could not compile this at all. The row was a
// `refuse` until the compound assignment was lowered to the trait's method; the
// promotion is in place, on the same path.
//
// The impl ignores `rhs` on purpose: a lowering that passed the operand by value
// would still print 100, but one that passed the wrong operand would read a value
// the impl never wrote.
// ---
use core::ops::BitOrAssign;

struct E(u8);

impl BitOrAssign for E {
    fn bitor_assign(&mut self, rhs: E) {
        let _ = rhs;
        self.0 = 100;
    }
}

fn main() {
    let mut a = E(1);
    let b = E(4);
    a |= b;
    println!("{}", a.0);
}
