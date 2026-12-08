// rustc admits a by-value `self` receiver in an object (it is object safe), and
// this build admits the object too. What it cannot do is *call* one: the value's
// size is unknown at the call, so the call is refused by name rather than
// dispatched with a pointer where a value is passed.
trait Shape {
    fn absorb(self) -> i64;
    fn area(&self) -> i64;
}

struct Square {
    side: i64,
}

impl Shape for Square {
    fn absorb(self) -> i64 {
        self.side
    }

    fn area(&self) -> i64 {
        self.side * self.side
    }
}

fn main() {
    let a = Square { side: 2 };
    let object: &dyn Shape = &a;
    println!("{}", object.absorb());
}
