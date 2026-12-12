// A derived impl over a generic parameter carries the trait as the
// parameter's bound through a method call: `impl<T: Clone> Clone for
// Wrapper<T>` clones `inner` through `T: Clone`, the way a hand-written
// generic impl does. This was a refusal until builtin-trait bounds
// dispatched through a generic receiver like user traits do.
#[derive(Clone)]
struct Wrapper<T> {
    inner: T,
}

fn main() {
    let wrapped = Wrapper { inner: 7u64 };
    println!("{}", wrapped.clone().inner);
}
