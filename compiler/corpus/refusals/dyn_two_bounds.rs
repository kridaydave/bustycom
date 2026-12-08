// `dyn Trait + Send`: an object naming a second bound. This build has no `Send`
// or `Sync` trait and nothing in the backend enforces a thread-safety promise, so
// the shape is refused by name rather than accepted as a table for the first
// bound alone — accepting it would claim a property nothing checks.
trait Shape {
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn main() {
    let a = Square { side: 2 };
    let object: &(dyn Shape + Send) = &a;
    println!("{}", object.area());
}
