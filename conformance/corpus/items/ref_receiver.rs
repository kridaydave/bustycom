// kind = "pass"
// stdout = "7\n7\n"
// exit = 0
//
// A `&self` method called through a reference to an instantiation: the receiver
// already is a reference, so the call passes it through instead of taking its
// address again.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Wrap<T> {
    v: T,
}

impl Show for Wrap<i64> {
    fn show(&self) -> i64 {
        self.v
    }
}

fn main() {
    let w: Wrap<i64> = Wrap { v: 7 };
    let r = &w;
    println!("{}", r.show());
    println!("{}", (&w).show());
}
