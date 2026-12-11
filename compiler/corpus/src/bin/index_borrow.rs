// A borrow of an element: `&ps[0]` names the indexed place, bounds-checked
// exactly as an index read is, and handed to the callee as the element's
// reference.
struct Point { x: i32 }

fn area(p: &Point) -> i32 {
    p.x
}

fn main() {
    let ps = [Point { x: 1 }, Point { x: 2 }];
    println!("{}", area(&ps[0]));
    println!("{}", area(&ps[1]));
}
