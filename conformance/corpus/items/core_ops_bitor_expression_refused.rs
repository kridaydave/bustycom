// kind = "pass"
// stdout = "100\n"
// exit = 0
//
// `a | b` where `E` implements `BitOr`. The operator is `BitOr::bitor(a, b)` —
// the method the impl wrote, receiver by value, the impl's `Output` as the type —
// so the impl returning 100 rather than 3 is the proof that the operator reached
// it: a fallback on the operands' representation would print `1 | 4`, which is 5.
//
// This case was `refuse` while the traits existed and nothing lowered them, which
// is promote debt paid here.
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
