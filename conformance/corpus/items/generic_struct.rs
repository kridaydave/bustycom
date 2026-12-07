// kind = "pass"
// stdout = "7\n4\n"
// exit = 0
//
// A generic struct instantiated with `i64`: construction through an associated
// function, a method from a concrete impl on the instantiation, and a field read.
// ---
struct Pair<T> {
    a: T,
    b: T,
}

impl<T> Pair<T> {
    fn new(a: T, b: T) -> Self {
        Self { a: a, b: b }
    }
}

impl Pair<i64> {
    fn sum(&self) -> i64 {
        self.a + self.b
    }
}

fn main() {
    let p = Pair::new(3, 4);
    println!("{}", p.sum());
    println!("{}", p.b);
}
