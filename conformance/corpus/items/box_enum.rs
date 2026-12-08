// kind = "pass"
// stdout = "25\n0\n"
// exit = 0
//
// A boxed enum: the tag and the payload live on the heap, and a `match` over the
// dereferenced value reads them there.
// ---
enum Shape {
    Square(i64),
    Empty,
}

fn area(shape: Box<Shape>) -> i64 {
    match *shape {
        Shape::Square(side) => side * side,
        Shape::Empty => 0,
    }
}

fn main() {
    println!("{}", area(Box::new(Shape::Square(5))));
    println!("{}", area(Box::new(Shape::Empty)));
}
