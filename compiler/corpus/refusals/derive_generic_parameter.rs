// A derived impl over a generic parameter is a bound on a prelude trait this
// build does not carry through a method call.
#[derive(Clone)]
struct Wrapper<T> {
    inner: T,
}

fn main() {
    let wrapped = Wrapper { inner: 7u64 };
    println!("{}", wrapped.clone().inner);
}
