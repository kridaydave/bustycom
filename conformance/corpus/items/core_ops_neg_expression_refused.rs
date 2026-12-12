// kind = "refuse"
// code = "BUSTY002"
// stdout = "-100\n"
// exit = 0
//
// The unary shape of the case beside it: `-a` where `E` implements `Neg`, which
// rustc negates through the impl and this build does not lower. Before the rows
// existed this program stopped at the import with the same code; now the refusal
// is about the operator, which is the wall that is actually standing.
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
