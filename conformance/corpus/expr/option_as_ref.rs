// kind = "pass"
// stdout = "true true\n7 1\ntrue\n42 42\n"
// exit = 0
//
// `o.as_ref()` answers the `Option<&T>` shape a `get` already returns — the tag
// beside the *address* of the payload, borrowed where it lives. Nothing is
// copied out of the option, which is what keeps the option's own value whole:
// the last line reads `n` after the borrow was taken and still finds 42 there.
// ---
struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let p: Option<Point> = Some(Point { x: 7, y: 1 });
    let view = p.as_ref();
    println!("{} {}", view.is_some(), p.is_some());
    match p.as_ref() {
        Some(q) => println!("{} {}", q.x, p.as_ref().unwrap().y),
        None => println!("none"),
    }
    let empty: Option<Point> = None;
    println!("{}", empty.as_ref().is_none());
    let n: Option<i32> = Some(42);
    println!("{} {}", n.as_ref().unwrap(), n.unwrap());
}
