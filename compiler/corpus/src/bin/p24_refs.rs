// References to a declared type in a signature, a borrow expression, and a
// mutation through `&mut`.
struct Point {
    x: i32,
    y: i32,
}

fn add(a: &Point, b: &Point) -> Point {
    Point { x: a.x + b.x, y: a.y + b.y }
}

fn shift(p: &mut Point, by: i32) {
    p.x = p.x + by;
    p.y = p.y - by;
}

fn sum(p: &Point) -> i32 {
    p.x + p.y
}

fn main() {
    let a = Point { x: 1, y: 2 };
    let b = Point { x: 10, y: 20 };
    let c = add(&a, &b);
    println!("{} {}", c.x, c.y);
    let mut d = Point { x: 5, y: 5 };
    shift(&mut d, 3);
    println!("{} {}", d.x, d.y);
    println!("{}", sum(&d));
    let r = &a;
    println!("{}", r.x);
}
