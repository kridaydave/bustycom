// kind = "error"
// code = "E0034"
//
// Two inherent impls of one associated function, called through the bare type
// name: rustc does not resolve an inherent item by the arguments, so the name has
// two answers.
// ---
struct S<T> {
    v: T,
}

impl S<i64> {
    fn join(a: S<i64>, b: S<i64>) -> i64 {
        a.v + b.v
    }
}

impl S<bool> {
    fn join(a: S<bool>, b: S<bool>) -> i64 {
        9
    }
}

fn main() {
    println!("{}", S::join(S { v: 1i64 }, S { v: 2i64 }));
}
