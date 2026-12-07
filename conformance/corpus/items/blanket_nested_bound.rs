// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A blanket impl whose bound cannot hold for a nested instantiation, beside a
// concrete impl for that instantiation: the blanket is not a candidate, so the
// concrete impl answers and there is no ambiguity.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Wrap<T> {
    v: T,
}

impl Show for Wrap<Wrap<i64>> {
    fn show(&self) -> i64 {
        2
    }
}

impl<T: Show> Show for Wrap<T> {
    fn show(&self) -> i64 {
        1
    }
}

fn main() {
    let w = Wrap { v: Wrap { v: 5i64 } };
    println!("{}", w.show());
}
