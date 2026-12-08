// A borrow of an element: `Index` is not a place here, so the borrow names the
// shape it met rather than the temporary-lifetime rule.
struct Point { x: i32 }

fn area(p: &Point) -> i32 {
    p.x
}

fn main() {
    let ps = [Point { x: 1 }, Point { x: 2 }];
    println!("{}", area(&ps[0]));
}
