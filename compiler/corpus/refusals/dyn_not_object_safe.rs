// A trait with an associated function and no receiver: a table of methods has
// nothing to dispatch that call on. It is rustc's own E0038 rule, reported at the
// `dyn` that asks for the object.
trait Shape {
    fn make() -> i64;
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn make() -> i64 {
        0
    }

    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn describe(s: &dyn Shape) -> i64 {
    s.area()
}

fn main() {
    let a = Square { side: 2 };
    println!("{}", describe(&a));
}
