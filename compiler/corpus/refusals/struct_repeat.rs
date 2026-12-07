// `[value; N]` needs `Copy`, and no struct in this build derives it.
struct Point {
    x: i32,
}

fn main() {
    let p = Point { x: 1 };
    let points = [p; 3];
    println!("{}", points[1].x);
}
