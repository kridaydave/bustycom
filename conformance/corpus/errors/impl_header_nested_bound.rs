// kind = "error"
// code = "E0277"
//
// A declaration's bound is an obligation through the whole header: an `impl` whose
// self type nests a type that requires `T: Show` owes that bound too.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Count {
    v: i64,
}

impl Show for Count {
    fn show(&self) -> i64 {
        self.v
    }
}

struct S<T: Show> {
    v: T,
}

struct Wrap<T> {
    inner: T,
}

impl<T> Show for Wrap<S<T>> {
    fn show(&self) -> i64 {
        1
    }
}

fn main() {
    let w: Wrap<S<Count>> = Wrap { inner: S { v: Count { v: 1 } } };
    println!("{}", w.show());
}
