// kind = "error"
// code = "E0271"
//
// A wrong binding in a bound on a trait's own parameter: a `Holder<K>` whose bound
// pins `Out` to `K`, instantiated at a type whose `Out` is `i64`.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

struct P {
    v: i64,
}

impl Add2<P> for P {
    type Output = i64;
    fn add2(&self, rhs: P) -> i64 {
        self.v + rhs.v
    }
}

struct Holder<K: Add2<K, Output = K>> {
    k: K,
}

fn main() {
    let h = Holder { k: P { v: 1 } };
    println!("{}", h.k.v);
}
