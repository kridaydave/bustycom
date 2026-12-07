// kind = "error"
// code = "E0599"
//
// A variant named through the wrong enum: rustc finds no such variant (`E0599`),
// not a missing field.
// ---
mod shapes {
    pub enum Color {
        Red,
    }

    pub enum Shape {
        Square(i32),
    }
}

fn main() {
    let s = shapes::Shape::Red;
    println!("{}", match s { shapes::Shape::Square(_) => 1, shapes::Shape::Red => 2 });
}
