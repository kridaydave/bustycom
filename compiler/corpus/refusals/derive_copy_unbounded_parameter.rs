// `impl<T> Copy for Wrapper<T>` promises `Copy` for a `T` that may own a buffer, so
// rustc refuses it with E0204 naming the parameter's field — the `Clone` impl beside
// it is bound so the copy is sound, and the `Copy` impl is not.
struct Wrapper<T> {
    inner: T,
}

impl<T: Copy> Clone for Wrapper<T> {
    fn clone(&self) -> Wrapper<T> {
        Wrapper { inner: self.inner }
    }
}

impl<T> Copy for Wrapper<T> {}

fn main() {
    let w: Wrapper<u64> = Wrapper { inner: 1 };
    let a = w;
    println!("{}", a.inner);
}
