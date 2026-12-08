// kind = "pass"
// stdout = "7\n3\n"
// exit = 0
//
// A boxed struct: the field reads go through the box's address, and `*b` moves
// the value out of the allocation into a binding of its own.
// ---
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let b = Box::new(Point { x: 3, y: 4 });
    println!("{}", b.x + b.y);
    let p = *b;
    println!("{}", p.x);
}
