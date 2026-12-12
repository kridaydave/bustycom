// kind = "error"
// code = "E0271"
//
// A generic implementing type whose binding is the parameter itself: an `Output`
// of `T` does not promise `i64`, so `impl<T> UInt for W<T>` fails for every
// instantiation. Skipping the binding check because the implementing type is open
// accepted this.
// ---
trait Add2<T> {
    type Output;
    fn add2(&self, rhs: T) -> Self::Output;
}

struct W<T> {
    v: T,
}

impl<T> Add2<i64> for W<T> {
    type Output = T;
    fn add2(&self, rhs: i64) -> T {
        self.v
    }
}

trait UInt: Add2<i64, Output = i64> {}

impl<T> UInt for W<T> {}

fn main() {
    let w = W { v: 5u8 };
    println!("{}", w.v);
}
