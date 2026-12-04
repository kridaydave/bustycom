//! Dynamic dispatch and vtable order: a change a compact layout could make
//! visible in the object even when the source is identical.

pub trait Shape {
    fn area(&self) -> f64;
    fn name(&self) -> &'static str;
}

pub struct Square(pub f64);
pub struct Circle(pub f64);

impl Shape for Square {
    fn area(&self) -> f64 {
        self.0 * self.0
    }
    fn name(&self) -> &'static str {
        "square"
    }
}

impl Shape for Circle {
    fn area(&self) -> f64 {
        3.141_592_653_589_793 * self.0 * self.0
    }
    fn name(&self) -> &'static str {
        "circle"
    }
}

pub fn describe(shapes: &[&dyn Shape]) -> (f64, usize) {
    let mut total = 0.0;
    let mut named = 0;
    for shape in shapes {
        total += shape.area();
        if !shape.name().is_empty() {
            named += 1;
        }
    }
    (total, named)
}

pub fn run() -> (f64, usize) {
    let square = Square(2.0);
    let circle = Circle(1.0);
    describe(&[&square, &circle])
}
