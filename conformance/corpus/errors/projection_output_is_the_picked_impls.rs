// kind = "error"
// code = "E0308"
//
// `n.add2(2i64)` answers the `i64` impl, whose `Output` is `i64`, so binding the
// call to a `u8` is rustc's E0308 `mismatched types`. A resolution that pooled the
// bindings of every impl of the trait would find `u8` among them and accept this.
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

fn main() {
    let n = N { v: 1 };
    let pooled: u8 = n.add2(2i64);
    println!("{}", pooled);
}
