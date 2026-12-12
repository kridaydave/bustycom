// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `use core::ops::Add;` and an impl of it, which is the shape a generic crate
// writes before it ever writes `a + b`: `type Output` bound by the impl, `Rhs`
// taken from the declaration's default, and the method reached by its trait path.
//
// This case was a `refuse` on this very import: `core::ops` shipped as a module
// with `Deref` and `Drop` resolving and nothing else in it. The operator traits are
// now declared rows, so the refusal is gone and the program compiles — a refusal
// the compiler outgrew is `promote` debt, and flipping it to `pass` is how the debt
// is paid. The name still ends in `_refused` because a branch may not remove a case
// master's scoreboard holds, and a rename reads as a removal; the name is the old
// contract, the header is the current one.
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
    let b = S(2);
    println!("{}", Add::add(a, b).0);
}
