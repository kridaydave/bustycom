// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// Two impls of the same trait at two argument lists, binding the same name to two
// types: the supertrait names one instantiation, and that one's binding is the
// answer. A check that pooled every impl of the trait would see both bindings and
// could accept a program rustc refuses.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

trait UInt: Add2<i64, Output = i64> {}

struct N {
    v: i64,
}

impl Add2<u8> for N {
    type Output = u8;
    fn add2(&self, rhs: u8) -> u8 {
        rhs
    }
}

impl Add2<i64> for N {
    type Output = i64;
    fn add2(&self, rhs: i64) -> i64 {
        self.v + rhs
    }
}

impl UInt for N {}

fn main() {
    let n = N { v: 3 };
    println!("{}", n.v + 4);
}
