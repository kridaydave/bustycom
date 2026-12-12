// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// The row that answers a binding is chosen by the subject as well as by the trait
// and its arguments: `S` binds `Output` to `i64` and `Other` binds it to `u8`, and
// the supertrait is on `S`. A selection that matched the trait and the arguments
// alone could read `Other`'s binding and answer with the wrong type.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}
trait U: Add2<i64, Output = i64> {}
struct S {
    v: i64,
}
struct Other {
    v: i64,
}
impl Add2<i64> for S {
    type Output = i64;
    fn add2(&self, rhs: i64) -> i64 {
        self.v + rhs
    }
}
impl Add2<i64> for Other {
    type Output = u8;
    fn add2(&self, rhs: i64) -> u8 {
        1
    }
}
impl U for S {}
fn main() {
    let s = S { v: 3 };
    println!("{}", s.add2(4));
}
