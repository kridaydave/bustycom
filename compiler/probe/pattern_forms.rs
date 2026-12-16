// Tuple, struct, or-pattern and guarded matches, and a destructuring let.
struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let p = Point { x: 3, y: 4 };
    let Point { x, y } = p;
    println!("{} {}", x, y);
    match (1, 2) {
        (0, v) => println!("zero {}", v),
        (v, 2) => println!("two {}", v),
        (v, _) => println!("first {}", v),
    }
    let n = 5;
    match n {
        1 | 2 => println!("low"),
        k if k > 3 => println!("high {}", k),
        k => println!("mid {}", k),
    }
    let payload = Some(7);
    match payload {
        Some(inner) if inner > 5 => println!("nested {}", inner),
        Some(inner) => println!("small {}", inner),
        None => println!("none"),
    }
}
