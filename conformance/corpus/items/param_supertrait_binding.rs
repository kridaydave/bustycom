// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A bound that writes a type argument and an associated-type binding together, in
// both places `core::ops` writes it: on a supertrait and on a type parameter. A
// list that mixes the two spellings used to be refused by name, which made the
// whole operator-trait shape unwritable. The argument list keeps its meaning: a
// call selects the instantiation the trait is applied at, and the supertrait's
// binding is checked against the impl that answers it.
// ---
trait Add2<Rhs> {
    type Output;
    fn add2(&self, rhs: Rhs) -> Self::Output;
}

trait UInt: Add2<i64, Output = i64> {}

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

fn twice<I: Add2<I, Output = I> + Copy>(x: I) -> I {
    x.add2(x)
}

fn main() {
    let n = N { v: 3 };
    println!("{}", n.add2(4));
}
