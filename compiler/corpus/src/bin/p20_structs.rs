// Named, tuple and unit structs: construction, field access, field assignment,
// and structs in a signature and a return type.
struct Point {
    x: i32,
    y: i32,
}

struct Pair(i32, bool);

struct Unit;

fn make(x: i32, y: i32) -> Point {
    Point { x: x, y: y }
}

fn sum(p: Point) -> i32 {
    p.x + p.y
}

fn main() {
    let p = Point { x: 3, y: 4 };
    println!("{} {}", p.x, p.y);
    println!("{}", sum(p));

    let mut q = make(10, 20);
    q.x = q.x + 1;
    q.y = q.y - 1;
    println!("{} {}", q.x, q.y);
    println!("{}", sum(q));

    let t = Pair(7, true);
    println!("{}", t.0);
    println!("{}", t.1);

    let u = Unit;
    let v = Unit;
    let w = u;
    let _unused = v;
    let _also = w;
    println!("{}", 1);
}
