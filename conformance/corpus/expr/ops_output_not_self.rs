// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// An impl whose `Output` is not the operand type: `E - E` answers an `i64`, so
// the expression's type is the binding, not `Self`. Reading it as `Self` would
// make this print the same number and type-check by luck; the answer printed is
// the impl's, and the field access below is on the binding rather than a struct.
// ---
use core::ops::Sub;

struct E(i64);

impl Sub for E {
    type Output = i64;
    fn sub(self, rhs: E) -> i64 {
        self.0 - rhs.0
    }
}

fn main() {
    let a = E(9);
    let b = E(4);
    let difference: i64 = a - b;
    println!("{}", difference);
}
