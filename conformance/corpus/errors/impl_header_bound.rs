// kind = "error"
// code = "E0277"
//
// A declaration's bound is an obligation on the impl header as well: an `impl<T>`
// for a type that requires `T: Show` has to declare it.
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

impl<T> Show for S<T> {
    fn show(&self) -> i64 {
        1
    }
}

fn main() {
    let s: S<Count> = S { v: Count { v: 7 } };
    println!("{}", s.show());
}
