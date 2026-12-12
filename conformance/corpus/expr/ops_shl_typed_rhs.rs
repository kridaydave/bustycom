// kind = "pass"
// stdout = "12\n"
// exit = 0
//
// A shift whose `Rhs` is not the operand type: `impl Shl<u32> for E` makes
// `a << 2u32` the call `Shl::shl(a, 2u32)`. The count is checked against the
// impl's parameter, which is what makes `a << 2u64` a type error rather than a
// shift by a truncated count.
// ---
use core::ops::Shl;

struct E(u8);

impl Shl<u32> for E {
    type Output = E;
    fn shl(self, rhs: u32) -> E {
        E(self.0 << rhs)
    }
}

fn main() {
    let a = E(3);
    println!("{}", (a << 2u32).0);
}
