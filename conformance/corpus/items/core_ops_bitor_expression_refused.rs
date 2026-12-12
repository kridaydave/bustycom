// kind = "refuse"
// code = "BUSTY002"
// stdout = "100\n"
// exit = 0
//
// An operator expression on a type that implements the trait: the impl exists,
// rustc compiles this and prints 100, and nothing in this build lowers `|` to
// `BitOr::bitor` yet. So the answer is the surface code with a sentence that is
// true — the operator is not lowered — rather than rustc's `E0277`, which would
// tell a crate its code is wrong when the compiler is the one that is unfinished.
// The impl returns 100 on operands 1
// and 4, so a fallback on the operands' representation would print 5 or 3 and
// show up here as the wrong answer rather than as a refusal.
// ---
use core::ops::BitOr;

struct E(u8);

impl BitOr for E {
    type Output = E;
    fn bitor(self, rhs: E) -> E {
        let _ = rhs;
        E(100)
    }
}

fn main() {
    let a = E(1);
    let b = E(4);
    println!("{}", (a | b).0);
}
