// A method whose parameter is an applied type carrying `Self`: `Pair<Self>` names a
// `Self` that `Pair`'s own fields require to be sized, which is a bound a dispatch
// through a table cannot satisfy. rustc refuses the trait itself, but with E0277
// ("the size for values of type `Self` cannot be known at compilation time") rather
// than E0038 — what fails is the type parameter's implicit `Sized` bound, not object
// safety — and this build reports the same code for the same reason. The check runs
// where the object is built, so the trait declaration alone is not what refuses it.
struct Pair<T> {
    a: T,
    b: T,
}

trait Same {
    fn same(&self, p: &Pair<Self>) -> bool;
}

struct P {
    n: i64,
}

impl Same for P {
    fn same(&self, p: &Pair<P>) -> bool {
        self.n == p.a.n
    }
}

fn main() {
    let p = P { n: 1 };
    let q = Pair { a: P { n: 1 }, b: P { n: 2 } };
    let object: &dyn Same = &p;
    println!("{}", object.same(&q));
}
