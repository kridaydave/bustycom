// A write through a `for` loop's binding over a borrowed slice: the binding is
// `&T`, as rustc's is, and writing an element through it is refused.
struct Point {
    x: i32,
}

fn main() {
    let points = [Point { x: 1 }];
    for p in &points {
        p.x = 2;
    }
    println!("{}", points[0].x);
}
