// An assignment to a field of an indexed value: a place here projects through
// fields or through an index, not through both.
struct Point {
    x: i32,
}

fn main() {
    let mut points = [Point { x: 1 }];
    points[0].x = 5;
    println!("{}", points[0].x);
}
