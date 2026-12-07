// kind = "pass"
// stdout = "12\n"
// exit = 0
//
// A function bounded on a trait, called through a reference: the bound is
// satisfied by the type the call instantiates it with.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct A {
    n: i64,
}

impl Show for A {
    fn show(&self) -> i64 {
        self.n
    }
}

fn twice<T: Show>(x: &T) -> i64 {
    x.show() + x.show()
}

fn main() {
    let a = A { n: 6 };
    println!("{}", twice(&a));
}
