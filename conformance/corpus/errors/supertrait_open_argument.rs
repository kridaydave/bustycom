// kind = "error"
// code = "E0277"
//
// An open argument in a supertrait: `impl<R> G<R> for S` owes `S: Add2<R>` for
// every `R`, and the crate only implements `Add2<i64>`. Answering the impl rows
// with an argument the call has not settled skipped the comparison and accepted
// this; rustc refuses it, because no impl promises every instantiation.
//
// A pin, not a master-versus-branch proof: `origin/master` reaches this same
// E0277 for the wrong reason (it refuses every parameterised supertrait), so this
// case cannot distinguish the two trees. It pins the defect the open-argument
// selection introduced.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

trait G<R>: Add2<R> {}

struct S {
    v: i64,
}

impl Add2<i64> for S {
    type Output = i64;
    fn add2(&self, rhs: i64) -> i64 {
        self.v + rhs
    }
}

impl<R> G<R> for S {}

fn main() {
    println!("{}", S { v: 1 }.v);
}
