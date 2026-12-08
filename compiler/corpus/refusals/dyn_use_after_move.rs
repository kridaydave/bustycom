// A `Box<dyn Trait>` owns its allocation exactly as a `Box<T>` does, so moving it
// consumes the binding and a later borrow of it is rustc's E0382 — the same rule
// the same program with a concrete `Box` already follows.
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
    let object: Box<dyn Shape> = Box::new(Square { side: 3 });
    let moved = object;
    println!("{} {}", moved.area(), object.area());
}
