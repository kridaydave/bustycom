// kind = "error"
// code = "E0119"
//
// A blanket impl of a trait on a generic type and a concrete impl of the same
// trait for an instantiation that meets the blanket's bound describe one type.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct A {
    v: i64,
}

impl Show for A {
    fn show(&self) -> i64 {
        self.v
    }
}

struct Wrap<T> {
    inner: T,
}

impl<T: Show> Show for Wrap<T> {
    fn show(&self) -> i64 {
        1
    }
}

impl Show for Wrap<A> {
    fn show(&self) -> i64 {
        2
    }
}

fn main() {
    let a = Wrap { inner: A { v: 3 } };
    println!("{}", a.show());
}
