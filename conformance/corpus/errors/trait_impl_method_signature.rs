// kind = "error"
// code = "E0053"
//
// An impl whose method returns a type the trait does not: rustc's
// `method `area` has an incompatible type for trait`, with its labels
// `expected `i64`, found `u8``. The trait asks for a signature, not just a name.
// ---
trait Shape {
    fn area(&self) -> i64;
}

struct Box2 {
    side: i64,
}

impl Shape for Box2 {
    fn area(&self) -> u8 {
        self.side as u8
    }
}

fn main() {
    let b = Box2 { side: 2 };
    println!("{}", b.area());
}
