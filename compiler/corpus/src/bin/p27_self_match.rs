// Matching through the receiver: `match self` in an `&self` method, a match on a
// field of the receiver, and a match on a borrow of a local. A payload read
// through a reference is bound by value in this build, so the arms below print a
// scalar payload the same way rustc's `&i64` binding does.

enum Shape {
    Dot,
    Line(i64),
}

impl Shape {
    fn sides(&self) -> i64 {
        match self {
            Shape::Dot => 0,
            Shape::Line(_) => 2,
        }
    }
}

struct Holder {
    shape: Shape,
}

impl Holder {
    fn name(&self) -> i64 {
        match self.shape {
            Shape::Dot => 1,
            Shape::Line(_) => 2,
        }
    }
}

fn describe(shape: &Shape) -> i64 {
    match shape {
        Shape::Dot => 10,
        Shape::Line(_) => 20,
    }
}

fn main() {
    let shape = Shape::Line(3);
    println!("{}", shape.sides());
    let holder = Holder { shape: Shape::Dot };
    println!("{}", holder.name());
    println!("{}", describe(&shape));
    let borrowed = &shape;
    match borrowed {
        Shape::Dot => println!("dot"),
        Shape::Line(n) => println!("line {}", n),
    }
    match shape {
        Shape::Dot => println!("value dot"),
        Shape::Line(n) => println!("value line {}", n),
    }
}
