// kind = "pass"
// stdout = "2 1 4\n6\n"
// exit = 0
//
// A vector of structs: the element is an ADT the backend lays out, and a read
// through an index projects into it.
// ---
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let mut ps: Vec<Point> = Vec::new();
    ps.push(Point { x: 1, y: 2 });
    ps.push(Point { x: 3, y: 4 });
    println!("{} {} {}", ps.len(), ps[0].x, ps[1].y);
    let mut sy = 0;
    for p in &ps {
        sy = sy + p.y;
    }
    println!("{}", sy);
}
