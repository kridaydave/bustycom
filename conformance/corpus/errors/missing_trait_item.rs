// kind = "error"
// code = "E0046"
//
// An impl that does not provide every method its trait declares.
// ---
trait Show {
    fn show(&self) -> i64;
    fn name(&self) -> i64;
}

struct A {
    n: i64,
}

impl Show for A {
    fn show(&self) -> i64 {
        self.n
    }
}

fn main() {
    let a = A { n: 1 };
    println!("{}", a.show());
}
