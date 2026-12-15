// kind = "pass"
// stdout = "1 2\n8\n"
// exit = 0
//
// A type's record is written only once every type its public fields name is
// itself carried, and a glob brings its names in the order the module declares
// them — so `Envelope` (whose only field is a `Point`) is met *before* `Point`.
// The set is closed to a fixpoint over the declared and the re-exported types
// together, so the order a crate writes its types in decides nothing: both
// cross, the enum whose variants hold one of them crosses, and so does the trait
// impl published beside them.
// ---
use helper::{Envelope, Named, Point, Shape};

fn main() {
    let envelope = Envelope { point: Point { x: 1, y: 2 } };
    println!("{} {}", envelope.point.x, envelope.point.y);
    let shape = Shape::Dot(Point { x: 2, y: 3 });
    let total = match shape {
        Shape::Dot(point) => point.x + point.y,
        Shape::Empty => 0,
    };
    println!("{}", total + envelope.name());
}
