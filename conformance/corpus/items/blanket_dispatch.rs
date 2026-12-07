// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A blanket impl and a concrete impl of one trait on one generic type, where the
// blanket's bound does not hold for the concrete impl's instantiation: coherence
// accepts the pair and dispatch has to reach the concrete impl, not the first one
// written.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Wrap<T> {
    inner: T,
}

impl<T: Show> Show for Wrap<T> {
    fn show(&self) -> i64 {
        1
    }
}

impl Show for Wrap<i64> {
    fn show(&self) -> i64 {
        self.inner
    }
}

fn main() {
    let a: Wrap<i64> = Wrap { inner: 3 };
    println!("{}", a.show());
}
