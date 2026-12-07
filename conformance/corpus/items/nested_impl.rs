// kind = "pass"
// stdout = "2\n15\n"
// exit = 0
//
// An impl whose self type is a nested instantiation, so the impl's parameter is
// settled from the receiver's inner argument rather than its outer one, and a
// bound on it is checked at that depth.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Count {
    v: i64,
}

impl Show for Count {
    fn show(&self) -> i64 {
        self.v
    }
}

struct Wrap<T> {
    inner: T,
}

impl<T> Wrap<Wrap<T>> {
    fn depth(&self) -> i64 {
        2
    }
}

impl<T: Show> Show for Wrap<Wrap<T>> {
    fn show(&self) -> i64 {
        self.inner.inner.show() + 10
    }
}

fn main() {
    let n: Wrap<Wrap<Count>> = Wrap { inner: Wrap { inner: Count { v: 5 } } };
    println!("{}", n.depth());
    println!("{}", n.show());
}
