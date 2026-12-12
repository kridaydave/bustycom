// kind = "error"
// code = "E0308"
//
// The same rule with an operand of another kind entirely: a `&str` is not the
// `S` the impl declared, so the addition is refused rather than performed on
// whatever the text's address and length look like.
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
    println!("{}", (a + "hi").0);
}
