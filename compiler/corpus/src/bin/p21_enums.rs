// Unit and payload variants, construction, and `match` over a known set with
// bindings and a `_`.
enum Shape {
    Empty,
    Circle(i32),
    Rect(i32, i32),
}

fn area(s: Shape) -> i32 {
    match s {
        Shape::Empty => 0,
        Shape::Circle(r) => r * r * 3,
        Shape::Rect(w, h) => w * h,
    }
}

fn name_tag(s: Shape) -> i32 {
    match s {
        Shape::Empty => 1,
        _ => 2,
    }
}

fn classify(n: i32) -> i32 {
    match n {
        0 => 100,
        1 => 101,
        _ => 102,
    }
}

fn flag(b: bool) -> i32 {
    match b {
        true => 7,
        false => 8,
    }
}

fn main() {
    println!("{}", area(Shape::Empty));
    println!("{}", area(Shape::Circle(2)));
    println!("{}", area(Shape::Rect(3, 5)));
    println!("{}", name_tag(Shape::Circle(1)));
    println!("{}", name_tag(Shape::Empty));
    println!("{}", classify(0));
    println!("{}", classify(1));
    println!("{}", classify(9));
    println!("{}", flag(true));
    println!("{}", flag(false));
}
