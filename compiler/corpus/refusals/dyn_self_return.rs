// A method that returns `Self`: the value's size is not known at a call through a
// table, so the trait cannot become an object. rustc's E0038, and this build's
// rule for the same reason.
trait Shape {
    fn again(&self) -> Self;
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn again(&self) -> Self {
        Square { side: self.side }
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
