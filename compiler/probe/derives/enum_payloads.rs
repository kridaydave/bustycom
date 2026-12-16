// A derived enum: unit, tuple and struct variants under Debug, Clone, PartialEq and Ord.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Empty,
    Dot(i32, i32),
    Named { label: &'static str },
}
fn main() {
    let shapes = vec![Shape::Dot(1, 2), Shape::Empty, Shape::Named { label: "sq" }];
    for s in &shapes {
        println!("{:?}", s);
    }
    println!("{} {}", shapes[0] == shapes[0].clone(), shapes[1] == shapes[2]);
    let mut sorted = shapes.clone();
    sorted.sort();
    println!("{:?}", sorted);
}
