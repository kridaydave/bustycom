// kind = "pass"
// stdout = "40 500 -1\nsome 4\nnone\n3 8\n5\nchain 4 5\n11 12\n"
// exit = 0
//
// `if let`: a refutable pattern with an `else`, an `else if let` chain, an `if let`
// without an `else`, a struct pattern, the whole `if let` as a value, a let-chain
// of two clauses and a plain condition, and a payload moved out of the scrutinee.
// ---
struct Point {
    x: i64,
    y: i64,
}

fn pick(a: Option<i64>, b: Option<i64>) -> i64 {
    if let Some(x) = a {
        x * 10
    } else if let Some(y) = b {
        y * 100
    } else {
        -1
    }
}

fn main() {
    let a: Option<i64> = Some(4);
    let b: Option<i64> = Some(5);
    let none: Option<i64> = None;
    println!("{} {} {}", pick(a, b), pick(none, b), pick(none, none));
    if let Some(x) = a {
        println!("some {x}");
    }
    if let Some(x) = none {
        println!("{x}");
    } else {
        println!("none");
    }
    let p = Point { x: 3, y: 8 };
    if let Point { x, y } = p {
        println!("{x} {y}");
    }
    let v = if let Some(n) = a { n + 1 } else { 0 };
    println!("{v}");
    if let Some(x) = a && let Some(y) = b && x < y {
        println!("chain {x} {y}");
    }
    let held: Option<Point> = Some(Point { x: 11, y: 12 });
    if let Some(head) = held {
        println!("{} {}", head.x, head.y);
    }
}
