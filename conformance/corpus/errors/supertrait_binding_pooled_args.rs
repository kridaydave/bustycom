// kind = "error"
// code = "E0271"
//
// The supertrait asks for `Add2<i64>`, whose impl binds `Output` to `i64`; the
// type also has an `Add2<u8>` impl whose `Output` is `u8`. A check that pooled the
// bindings of every impl of the trait found `u8` among them and accepted this.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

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

trait UInt: Add2<i64, Output = u8> {}

impl UInt for N {}

fn main() {
    println!("{}", N { v: 1 }.v);
}
