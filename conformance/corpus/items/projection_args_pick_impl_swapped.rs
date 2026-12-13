// kind = "pass"
// stdout = "5\n4\n"
// exit = 0
// ---
//
// One type implemented at two argument lists of one trait, each call picked by
// the argument it writes: `n.add2(4i64)` answers the `i64` impl's `Output` and
// `n.add2(4u8)` the `u8` impl's. The signature carries its receiver first, so the
// arguments a call wrote line up with the parameters after it — reading them from
// the first parameter instead made every such call ambiguous.
//
// The same pair in the other declaration order, because which impl was read first
// is not part of the answer.
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

struct N {
    v: i64,
}

impl Add2<i64> for N {
    type Output = i64;
    fn add2(&self, rhs: i64) -> i64 {
        self.v + rhs
    }
}

impl Add2<u8> for N {
    type Output = u8;
    fn add2(&self, rhs: u8) -> u8 {
        rhs
    }
}

fn main() {
    let n = N { v: 1 };
    let wide: i64 = n.add2(4i64);
    let narrow: u8 = n.add2(4u8);
    println!("{}", wide);
    println!("{}", narrow);
}
