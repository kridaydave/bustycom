// `impl<T: Copy> Copy for Wrapper<T>` covers the instantiations that satisfy the
// bound and no others: `Wrapper<String>` fails it, so the value is moved and the
// second use is rustc's E0382.
struct Wrapper<T> {
    inner: T,
}

impl<T: Copy> Clone for Wrapper<T> {
    fn clone(&self) -> Wrapper<T> {
        Wrapper { inner: self.inner }
    }
}

impl<T: Copy> Copy for Wrapper<T> {}

fn main() {
    let w: Wrapper<String> = Wrapper { inner: String::from("x") };
    let a = w;
    let b = w;
    println!("{} {}", a.inner, b.inner);
}
