// kind = "pass"
// stdout = "3\n5\n"
// exit = 0
//
// `impl BitOr for E` and both ways a caller reaches the method the row declares:
// `a.bitor(b)` through method resolution on the trait, and `BitOr::bitor(a, b)`
// through the trait path. `BitOr` is written with no argument, so the `Rhs`
// parameter is the declaration's default `Self`, and the impl owes `Output`.
//
// The value the method returns is what prints, which is the whole point of
// accepting the impl: an `impl` that existed but could not be called would let a
// crate's import resolve and then fail one wall later, worse than the refusal it
// replaced.
// ---
use core::ops::BitOr;

struct E(u64);

impl BitOr for E {
    type Output = E;
    fn bitor(self, rhs: E) -> E {
        E(self.0 | rhs.0)
    }
}

fn main() {
    let a = E(1);
    let b = E(2);
    println!("{}", a.bitor(b).0);
    println!("{}", BitOr::bitor(E(1), E(4)).0);
}
