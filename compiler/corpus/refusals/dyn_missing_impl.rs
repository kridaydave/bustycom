// A value that does not implement the trait cannot become a trait object: the
// table has no method to point at. rustc refuses the coercion with E0277, and so
// does this build.
trait Shape {
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

struct Other {
    n: i64,
}

impl Shape for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn main() {
    let o = Other { n: 1 };
    let object: &dyn Shape = &o;
    println!("{}", object.area());
}
