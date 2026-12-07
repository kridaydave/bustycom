// kind = "error"
// code = "E0277"
//
// A bound on the declaration is an obligation at every instantiation, not only at
// a function's call site.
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

fn main() {
    let s: S<bool> = S { v: true };
    println!("{}", 1);
}
