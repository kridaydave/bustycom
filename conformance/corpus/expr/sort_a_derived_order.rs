// kind = "pass"
// stdout = "Empty\nDot(1, 5)\nDot(2, 1)\nNamed { label: \"sq\" }\ntrue true\n"
// exit = 0
//
// `v.sort()` over an enum whose `Ord` is derived: the sort compares two elements by
// calling the comparator the derive wrote, so the order is the variants' own —
// declaration order first, then the payload's — and not the order of the elements'
// bytes in the buffer, which would put a two-variant enum in whatever order the
// tag's bytes happened to have.
//
// The payloads are a tuple and a named field holding a `String`, so the comparator
// is exercised on the two shapes of variant payload a real enum carries.
// ---
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Empty,
    Dot(i32, i32),
    Named { label: String },
}
fn main() {
    let shapes = vec![Shape::Dot(2, 1), Shape::Named { label: String::from("sq") }, Shape::Empty, Shape::Dot(1, 5)];
    let mut sorted = shapes.clone();
    sorted.sort();
    for s in &sorted {
        println!("{:?}", s);
    }
    println!("{} {}", sorted[0].clone() < sorted[3].clone(), sorted[0].clone() == sorted[0].clone());
}
