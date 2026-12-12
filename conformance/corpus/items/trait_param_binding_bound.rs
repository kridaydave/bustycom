// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// A binding inside a bound on a trait's own parameter: a `Holder<K>` whose `Add2`
// bound pins `Out` to `K` names `K` at the position it holds in the declared
// list, which is one past
// `Self`. A list that resolved it before `Self` was in place shifted the argument
// onto `Self` and asked a question about the wrong type.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

struct P {
    v: i64,
}

impl Add2<P> for P {
    type Output = P;
    fn add2(&self, rhs: P) -> P {
        P { v: self.v + rhs.v }
    }
}

struct Holder<K: Add2<K, Output = K>> {
    k: K,
}

fn main() {
    let h = Holder { k: P { v: 1 } };
    println!("{}", h.k.v);
}
