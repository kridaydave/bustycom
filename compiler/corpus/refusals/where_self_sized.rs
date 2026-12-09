// `where Self: Sized` constrains the implementing type itself, and an impl's own
// `Self` is not one of the parameters this build folds a bound into: refused by
// name rather than dropped, because a dropped bound accepts an impl rustc rejects.
trait Show {
    fn show(&self) -> i64;
}

struct S<T> {
    v: T,
}

impl<T> Show for S<T>
where
    Self: Sized,
{
    fn show(&self) -> i64 {
        1
    }
}

fn main() {
    println!("{}", S { v: 1 }.show());
}
