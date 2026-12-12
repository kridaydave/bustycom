// kind = "error"
// code = "E0308"
//
// The right operand of a dispatched operator is the impl's argument, so it is
// judged against the parameter the impl declared. `impl Add for S` means
// `Add<S>`, and an `i64` where that `S` belongs is rustc's E0308 — not a struct
// read out of an integer's low byte, which is what accepting it would compute.
// ---
use core::ops::Add;

struct S(u8);

impl Add for S {
    type Output = S;
    fn add(self, rhs: S) -> S {
        S(self.0 + rhs.0)
    }
}

fn main() {
    let a = S(1);
    println!("{}", (a + 300i64).0);
}
