// kind = "pass"
// stdout = "5\n15\n"
// exit = 0
//
// `a + b` on a struct with `impl Add`: the operator is `Add::add(a, b)`, and the
// second addition consumes the first one's answer, so the value that flows on is
// the impl's `Output` rather than the operand type assumed.
// ---
use core::ops::Add;

struct E(i64);

impl Add for E {
    type Output = E;
    fn add(self, rhs: E) -> E {
        E(self.0 + rhs.0)
    }
}

fn main() {
    let a = E(1);
    let b = E(4);
    let sum = a + b;
    println!("{}", sum.0);
    println!("{}", (sum + E(10)).0);
}
