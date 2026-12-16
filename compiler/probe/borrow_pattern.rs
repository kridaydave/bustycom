// Matching a reference: rustc's default binding mode makes `v` a `&i32`, so the
// body dereferences it. This is the idiom that reads an `Option` without moving it.
enum Shape {
    Dot(i32),
    Line,
}

fn main() {
    let opt: Option<i32> = Some(5);
    if let Some(v) = &opt {
        println!("{}", *v * 2);
    }
    let shapes = vec![Shape::Dot(3), Shape::Line];
    for shape in shapes.iter() {
        match shape {
            Shape::Dot(n) => println!("dot {}", *n),
            Shape::Line => println!("line"),
        }
    }
}
