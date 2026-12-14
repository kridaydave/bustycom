// kind = "pass"
// stdout = "5\n24\n"
// exit = 0
//
// The operator traits written through the imported module alias: `use std::ops;`
// then `impl ops::Add for Flags` and the four compound-assignment traits. The
// qualifier is the alias, so the impl names the row `impl core::ops::Add` names,
// and the operators themselves are expressions over the struct — `a + b` and the
// four compound-assignment forms — which is the half a lowering could get
// silently wrong.
//
// Each assignment operand is a value the impl writes through, so a build that
// dropped the right-hand side or lowered the compound bit-and to the bit-or
// prints something else: six plus three, then and 13, then or 16, then xor 1, is 24.
// ---
use std::ops;

#[derive(Copy, Clone)]
struct Flags(u16);

impl ops::Add for Flags {
    type Output = Flags;
    fn add(self, rhs: Flags) -> Flags {
        Flags(self.0 + rhs.0)
    }
}

impl ops::AddAssign for Flags {
    fn add_assign(&mut self, rhs: Flags) {
        self.0 = self.0 + rhs.0;
    }
}

impl ops::BitAndAssign for Flags {
    fn bitand_assign(&mut self, rhs: Flags) {
        self.0 = self.0 & rhs.0;
    }
}

impl ops::BitOrAssign for Flags {
    fn bitor_assign(&mut self, rhs: Flags) {
        self.0 = self.0 | rhs.0;
    }
}

impl ops::BitXorAssign for Flags {
    fn bitxor_assign(&mut self, rhs: Flags) {
        self.0 = self.0 ^ rhs.0;
    }
}

fn main() {
    println!("{}", (Flags(2) + Flags(3)).0);
    let mut f = Flags(6);
    f += Flags(3);
    f &= Flags(13);
    f |= Flags(16);
    f ^= Flags(1);
    println!("{}", f.0);
}
