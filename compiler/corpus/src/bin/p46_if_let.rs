// `if let`, in the shapes a program writes it: a refutable pattern with and
// without an `else`, an `else if let` chain, a struct pattern, slice patterns, the
// whole `if let` as a value, `while let` as the loop it means, and let-chains whose
// clauses decide together. Every value here is one of the two tags an `Option` has,
// so the branch taken is the pattern's and not the program's.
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

fn early(v: Option<i64>, give_up: bool) -> i64 {
    if let Some(n) = v {
        if give_up {
            return -n;
        }
        return n + 1;
    }
    -100
}

fn main() {
    let a: Option<i64> = Some(4);
    let b: Option<i64> = Some(5);
    let none: Option<i64> = None;
    println!("{} {} {}", pick(a, b), pick(none, b), pick(none, none));

    if let Some(x) = a {
        println!("some {}", x);
    }
    if let Some(x) = none {
        println!("unreachable {}", x);
    } else {
        println!("none branch");
    }
    if let Some(x) = none {
        println!("unreachable {}", x);
    }

    let p = Point { x: 3, y: 8 };
    if let Point { x, y } = p {
        println!("point {} {}", x, y);
    }
    if let Point { x, .. } = p && x > 2 {
        println!("wide {}", x);
    }

    let arr = [7, 8, 9];
    if let [first, second, ..] = arr {
        println!("slice {} {}", first, second);
    }
    let pair = [1, 2];
    if let [q, r] = pair {
        println!("pair {} {}", q, r);
    }

    let value = if let Some(n) = a { n + 1 } else { 0 };
    let missing = if let Some(n) = none { n + 1 } else { 0 };
    println!("value {} {}", value, missing);

    let mut i = 0;
    let mut feed: Option<i64> = Some(2);
    while let Some(v) = feed {
        i = i + v;
        feed = if i < 8 { Some(i) } else { None };
    }
    println!("feed {}", i);

    let mut odds = 0;
    let mut next: Option<i64> = Some(1);
    while let Some(v) = next {
        next = if v < 5 { Some(v + 1) } else { None };
        if v % 2 == 0 {
            continue;
        }
        odds = odds + v;
    }
    println!("odds {}", odds);

    if let Some(x) = a && let Some(y) = b && x < y {
        println!("chain {} {}", x, y);
    } else {
        println!("no chain");
    }
    if let Some(x) = a && let Some(y) = none {
        println!("both {} {}", x, y);
    } else {
        println!("not both");
    }
    if a.is_some() && let Some(x) = a && x > 3 {
        println!("mixed {}", x);
    }

    let held: Option<Point> = Some(Point { x: 11, y: 12 });
    if let Some(head) = held {
        println!("held {} {}", head.x, head.y);
    }

    println!("{} {} {}", early(a, false), early(a, true), early(none, false));

    let mut seen = 0;
    let mut tick = 0;
    while let Point { x, .. } = p && tick < 2 {
        seen = seen + x;
        tick = tick + 1;
    }
    println!("seen {} {}", seen, tick);
}
