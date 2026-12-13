// kind = "error"
// code = "E0277"
//
// `M` implements `Add` at two right-hand types and not at `i32`. An unsuffixed
// integer operand that nothing else constrains falls back to `i32` — rustc's rule,
// and its `cannot add i32 to M` is what this pins — so the operator has no impl to
// dispatch to and the program is refused.
//
// The failure this guards is the opposite: reading the receiver alone answered
// whichever impl was declared first and settled the literal on its parameter, so a
// program rustc rejects compiled here and printed that impl's answer.
// ---
use core::ops::Add;

struct M {
    v: i64,
}

impl Add<u8> for M {
    type Output = i64;
    fn add(self, r: u8) -> i64 {
        self.v + r as i64
    }
}

impl Add<i64> for M {
    type Output = i64;
    fn add(self, r: i64) -> i64 {
        self.v * 100 + r
    }
}

fn main() {
    println!("{}", M { v: 1 } + 2);
}
