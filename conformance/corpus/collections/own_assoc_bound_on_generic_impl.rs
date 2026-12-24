// kind = "pass"
// stdout = "5\n"
// exit = 0
// ---
// A method's own `impl Trait` parameter on a generic type — `fn extend(&mut
// self, iter: impl IntoIterator<Item = T>)` — binds its associated type to the
// **impl's** parameter, not to the method's own argument. The receiver is
// `Builder<u64>` and `Item` is `u64`; reading the binding against only the
// method's parameter list asks for `Item = Vec<u64>`. `proc-macro2`'s
// `RcVecBuilder::extend` is the shape, called with another generic `IntoIterator`
// impl's value.
struct Builder<T> {
    items: Vec<T>,
}

impl<T> Builder<T> {
    fn new() -> Builder<T> {
        Builder { items: Vec::new() }
    }

    fn extend(&mut self, iter: impl IntoIterator<Item = T>) {
        for x in iter {
            self.items.push(x);
        }
    }

    fn len(&self) -> usize {
        self.items.len()
    }
}

struct Held<T> {
    items: Vec<T>,
}

impl<T> IntoIterator for Held<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> std::vec::IntoIter<T> {
        self.items.into_iter()
    }
}

fn main() {
    let mut b: Builder<u64> = Builder::new();
    b.extend(vec![1u64, 2, 3]);
    b.extend(Held { items: vec![4u64, 5] });
    println!("{}", b.len());
}
