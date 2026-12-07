// kind = "pass"
// stdout = "42\n"
// exit = 0
//
// A trait implemented generically for a wrapper whose own type argument is
// itself an instantiation: `Wrap<Count>` is one instantiation of `Wrap<T>`, and
// the impl that applies is `impl<T: Show> Show for Wrap<T>`.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Count {
    v: i64,
}

struct Wrap<T> {
    inner: T,
}

impl Show for Count {
    fn show(&self) -> i64 {
        self.v
    }
}

impl<T: Show> Show for Wrap<T> {
    fn show(&self) -> i64 {
        self.inner.show() * 2
    }
}

fn main() {
    let w: Wrap<Count> = Wrap { inner: Count { v: 21 } };
    println!("{}", w.show());
}
