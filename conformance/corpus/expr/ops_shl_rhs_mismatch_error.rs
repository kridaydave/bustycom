// kind = "error"
// code = "E0308"
//
// A shift's count is not free: `impl Shl<u32> for E` makes `a << 2u64` a `u64`
// passed where a `u32` belongs, which is E0308 rather than a shift by a count
// truncated to fit.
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
    println!("{}", (a << 2u64).0);
}
