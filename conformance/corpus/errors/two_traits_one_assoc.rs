// kind = "error"
// code = "E0034"
//
// Two traits that both declare one associated function, called through the bare
// type name: the arguments fit one of them, but rustc refuses a name two traits
// provide rather than picking by the arguments.
// ---
trait Join {
    fn join(a: Self, b: Self) -> i64;
}

trait Merge {
    fn join(a: Self, b: Self) -> i64;
}

struct S<T> {
    v: T,
}

impl Join for S<i64> {
    fn join(a: S<i64>, b: S<i64>) -> i64 {
        3
    }
}

impl Merge for S<bool> {
    fn join(a: S<bool>, b: S<bool>) -> i64 {
        4
    }
}

fn main() {
    println!("{}", S::join(S { v: 1i64 }, S { v: 2i64 }));
}
