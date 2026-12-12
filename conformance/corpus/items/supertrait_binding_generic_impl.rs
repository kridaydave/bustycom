// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A generic implementing type: `impl<T> Add2<i64> for W<T>` binds `Output` to a
// type that does not depend on `T`, so it keeps the supertrait's promise for every
// instantiation and `impl<T> UInt for W<T>` is accepted. This is the shape the
// `core::ops` family is written in.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

trait UInt: Add2<i64, Output = i64> {}

struct W<T> {
    v: T,
}

impl<T> Add2<i64> for W<T> {
    type Output = i64;
    fn add2(&self, rhs: i64) -> i64 {
        rhs + 1
    }
}

impl<T> UInt for W<T> {}

fn main() {
    let w = W { v: 5u8 };
    println!("{}", w.add2(2));
}
