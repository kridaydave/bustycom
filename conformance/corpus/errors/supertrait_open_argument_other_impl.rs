// kind = "error"
// code = "E0277"
//
// A blanket impl of the supertrait for an unrelated type does not answer an open
// argument: `impl<R> G<R> for S` owes `S: Add2<R>`, and `impl<R> Add2<R> for
// Other` promises nothing about `S`. Selecting the blanket row by the trait and
// the arguments alone accepted this for any subject; rustc refuses with
// `the trait bound `S: Add2<R>` is not satisfied`.
//
// A pin, not a master-versus-branch proof: `origin/master` reaches this same
// E0277 for the wrong reason (it refuses every parameterised supertrait), so this
// case cannot distinguish the two trees. It pins the defect the blanket scan
// introduced, which only this branch can have.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

trait G<R>: Add2<R> {}

struct S {
    v: i64,
}

struct Other {
    v: i64,
}

impl<R> Add2<R> for Other {
    type Output = i64;
    fn add2(&self, rhs: R) -> i64 {
        self.v
    }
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
