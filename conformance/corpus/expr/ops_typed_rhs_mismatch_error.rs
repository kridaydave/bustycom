// kind = "error"
// code = "E0308"
//
// The impl may take a right operand that is not its own type — `Add<u32> for S` is
// the spelling — and the operand is judged against *that* parameter. `a + 300i64`
// is then an `i64` where a `u32` belongs: E0308, not a widening of the operand to
// the parameter's width. A lowering that took the right operand's type from the
// operator instead of from the impl would accept this and compute on the truncated
// value.
//
// Measured against `05edf3550`, the tree before the operator lowering
// (#301): that build has no lowering to judge, so it refuses the operator.
// The lowering this row guards is the one that reads the right operand's
// type from the impl; a build that took it from the operator would compute
// on a value truncated to the left operand's width, which is how the class
// printed `45` for `S(1) + 300i64` (`1 + (300 as u8)`).
// ---
use core::ops::Add;

struct S(u8);

impl Add<u32> for S {
    type Output = S;
    fn add(self, rhs: u32) -> S {
        S(self.0.wrapping_add(rhs as u8))
    }
}

fn main() {
    let a = S(1);
    println!("{}", (a + 300i64).0);
}
