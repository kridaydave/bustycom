// A builtin trait written as a generic bound dispatches through the
// parameter like a user trait does: `clone`, `==`, `T::default()` and `{:?}`
// on a `T` whose bound is spelled at the function, with the concrete
// instantiations being the scalar leaves this build always had.
fn dup<T: Clone>(x: &T) -> T {
    x.clone()
}

fn same<T: PartialEq>(a: &T, b: &T) -> bool {
    a == b
}

fn fresh<T: Default>() -> T {
    T::default()
}

fn show<T: std::fmt::Debug>(x: &T) {
    println!("{:?}", x);
}

fn main() {
    println!("{} {}", dup(&3i64), same(&1i64, &2i64));
    println!("{}", fresh::<i64>());
    show(&3i64);
}
