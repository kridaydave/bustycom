// kind = "pass"
// stdout = "-100\n"
// exit = 0
//
// `-a` where `E` implements `Neg`, which is `Neg::neg(a)`: the impl answers -100
// on an operand holding 1, so a unary sign applied to the representation would
// print -1 instead.
//
// This case was `refuse` while the traits existed and nothing lowered them, which
// is promote debt paid here.
// ---
use core::ops::Neg;

struct E(i8);

impl Neg for E {
    type Output = E;
    fn neg(self) -> E {
        let _ = self;
        E(-100)
    }
}

fn main() {
    let a = E(1);
    println!("{}", (-a).0);
}
