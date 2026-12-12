// kind = "error"
// code = "E0271"
//
// A binding inside a bound on a *trait's own* parameter, read where an impl
// supplies the argument: the declaration asks `K` to answer with an `Output` of
// `K`, and `impl Add2<P> for P` binds that `Output` to `u8`. The bound on the
// parameter was checked for the trait alone and the binding was never compared;
// rustc refuses `impl C<P> for W` with a type mismatch resolving the associated
// type against `P`.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

trait C<K: Add2<K, Output = K>> {
    fn k(&self) -> i64;
}

struct P {
    v: i64,
}

struct W {
    v: i64,
}

impl Add2<P> for P {
    type Output = u8;
    fn add2(&self, rhs: P) -> u8 {
        1
    }
}

impl C<P> for W {
    fn k(&self) -> i64 {
        self.v
    }
}

fn main() {
    println!("{}", W { v: 1 }.v);
}
