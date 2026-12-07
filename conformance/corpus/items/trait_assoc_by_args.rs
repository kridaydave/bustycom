// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// One trait implemented for two instantiations of a generic type, its associated
// function called through the bare type name: the written arguments name the impl,
// which is how rustc resolves it.
// ---
trait Join {
    fn join(a: Self, b: Self) -> i64;
}

struct S<T> {
    v: T,
}

impl Join for S<i64> {
    fn join(a: S<i64>, b: S<i64>) -> i64 {
        a.v + b.v - 2
    }
}

impl Join for S<bool> {
    fn join(a: S<bool>, b: S<bool>) -> i64 {
        9
    }
}

fn main() {
    println!("{}", S::join(S { v: 1i64 }, S { v: 2i64 }));
}
