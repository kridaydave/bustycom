// kind = "error"
// code = "E0308"
//
// `a & b` dispatches to `BitAnd::bitand`, and `b` is that method's argument, so it
// is judged against the parameter the impl declared. `impl BitAnd for S` means
// `BitAnd<S>`, and an `i64` where that `S` belongs is rustc's E0308. This is the
// BitAnd row of the operator table: the lowering names a trait and a method per
// operator, so a row lost for one operator leaves the others working and nothing
// in the corpus says so.
//
// Measured against `05edf3550`, the tree before the operator lowering
// (#301): that build has no lowering to judge, so it refuses the operator.
// The lowering this row guards is the one that reads the right operand's
// type from the impl; a build that took it from the operator would compute
// on a value truncated to the left operand's width, which is how the class
// printed `45` for `S(1) + 300i64` (`1 + (300 as u8)`).
// ---
use core::ops::BitAnd;

struct S(u8);

impl BitAnd for S {
    type Output = S;
    fn bitand(self, rhs: S) -> S {
        S(self.0 & rhs.0)
    }
}

fn main() {
    let a = S(3);
    println!("{}", (a & 300i64).0);
}
