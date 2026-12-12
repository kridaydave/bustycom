// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The wrapper idiom, which is the shape `core::ops` is written in: an impl for
// `Wrap<T>` whose binding names the same parameter, answering an obligation whose
// binding names it too. A check that compared a substituted wanted type against
// the binding as written refused every such impl, which is the idiom this PR
// exists to unlock.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}
struct Wrap<T> {
    v: T,
}
impl<T> Add2<Wrap<T>> for Wrap<T> {
    type Output = Wrap<T>;
    fn add2(&self, rhs: Wrap<T>) -> Wrap<T> {
        rhs
    }
}
trait C<K: Add2<K, Output = K>> {
    fn f(&self) -> i64;
}
struct W {
    v: i64,
}
impl C<Wrap<i64>> for W {
    fn f(&self) -> i64 {
        self.v
    }
}
fn main() {
    println!("{}", W { v: 1 }.f());
}
