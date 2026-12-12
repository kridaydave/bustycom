// kind = "error"
// code = "E0271"
//
// A supertrait binding the implementing type does not keep: the declaration asks
// the supertrait's `Output` to be `u8`, and
// `impl Add2<i64> for N` binds it to `i64`. The binding is carried and checked,
// not dropped — a dropped one accepts an impl of `UInt` for a type whose
// operator answers the wrong type.
// ---
trait Add2<Rhs> {
    type Output;
    fn add2(&self, rhs: Rhs) -> Self::Output;
}

trait UInt: Add2<i64, Output = u8> {}

struct N {
    v: i64,
}

impl Add2<i64> for N {
    type Output = i64;
    fn add2(&self, rhs: i64) -> i64 {
        self.v + rhs
    }
}

impl UInt for N {}

fn main() {
    let n = N { v: 1 };
    println!("{}", n.add2(2));
}
