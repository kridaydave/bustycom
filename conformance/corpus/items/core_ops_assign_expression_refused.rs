// kind = "refuse"
// code = "BUSTY002"
// stdout = "100\n"
// exit = 0
//
// The compound-assignment spelling of the case beside it, where `E` implements
// `BitOrAssign`. The syntax layer lowers a compound assignment to a read of the
// place, the plain operator and a write back, so the checker sees the plain
// operator and cannot tell the two spellings apart; a subject that implements only
// the compound trait is asked of that trait, and the refusal says which it found.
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
