// kind = "error"
// code = "E0050"
//
// An impl whose method takes a parameter the trait does not: rustc's
// `method `area` has 2 parameters but the declaration in trait `Shape::area`
// has 1`, counting the receiver as one.
// ---
trait Shape {
    fn area(&self) -> i64;
}

struct Box2 {
    side: i64,
}

impl Shape for Box2 {
    fn area(&self, scale: i64) -> i64 {
        self.side * scale
    }
}

fn main() {
    let b = Box2 { side: 2 };
    println!("{}", b.area());
}
