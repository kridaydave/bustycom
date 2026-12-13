// kind = "error"
// code = "E0368"
//
// `M` implements `Add` and not `AddAssign`, while the source asks for the compound
// trait — rustc's "binary assignment operation cannot be applied to type `M`".
//
// The desugaring this pins against answers the same program by building a plain
// addition and an assignment, which the plain impl accepts: a program rustc refuses
// would compile, and would read the place twice where rustc reads it once.
// ---
use core::ops::Add;

struct M {
    v: i64,
}

impl Add<u8> for M {
    type Output = M;
    fn add(self, r: u8) -> M {
        M { v: self.v + r as i64 }
    }
}

fn main() {
    let mut m = M { v: 1 };
    m += 2u8;
    println!("{}", m.v);
}
