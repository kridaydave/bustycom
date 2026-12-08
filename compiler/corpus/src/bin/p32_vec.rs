// Vectors: `Vec::new` and `Vec::with_capacity`, `push` with its growth, `len` and
// `capacity`, an index read and write, `&v` and `&v[a..b]` as slices, `for` over a
// vector by reference and by value, `pop` with the `Option` it answers, `clear`,
// a vector of structs, and a vector held in a struct field.
struct Point {
    x: i64,
    y: i64,
}

struct Track {
    points: Vec<Point>,
    count: i64,
}

fn sum(s: &[i64]) -> i64 {
    let mut total = 0;
    for x in s {
        total = total + x;
    }
    total
}

fn build(n: i64) -> Vec<i64> {
    let mut v: Vec<i64> = Vec::with_capacity(3);
    let mut i = 0;
    while i < n {
        v.push(i * i);
        i = i + 1;
    }
    v
}

fn widen(mut v: Vec<i64>) -> Vec<i64> {
    v.push(99);
    v
}

fn main() {
    let mut v: Vec<i64> = Vec::new();
    println!("{} {}", v.len(), v.capacity());
    v.push(10);
    v.push(20);
    v.push(30);
    println!("{} {}", v.len(), v.capacity());
    v.push(40);
    println!("{} {}", v.len(), v.capacity());

    v[0] = 11;
    println!("{} {} {}", v[0], v[1], v[3]);
    println!("{}", sum(&v));
    println!("{}", sum(&v[2..]));
    println!("{}", sum(&v[..1]));

    let mut total = 0;
    for x in &v {
        total = total + x;
    }
    println!("{}", total);

    println!("{} {}", v.pop().is_some(), v.len());
    println!("{}", v.pop().is_none());
    println!("{} {}", v.len(), v.capacity());
    let mut popped = 0;
    while v.pop().is_some() {
        popped = popped + 1;
    }
    println!("{} {}", popped, v.len());

    v.push(5);
    v.clear();
    println!("{} {}", v.len(), v.capacity());

    let w = build(5);
    println!("{} {}", w.len(), w.capacity());
    let mut squares = 0;
    for x in w {
        squares = squares + x;
    }
    println!("{}", squares);

    let u = widen(build(2));
    println!("{} {}", u.len(), u[u.len() - 1]);

    let mut bytes: Vec<u8> = Vec::new();
    bytes.push(1);
    println!("{}", bytes.capacity());

    let mut t = Track { points: Vec::new(), count: 0 };
    t.points.push(Point { x: 1, y: 2 });
    t.points.push(Point { x: 3, y: 4 });
    t.count = t.count + 2;
    let mut sy = 0;
    let mut k = 0;
    while k < t.points.len() {
        sy = sy + t.points[k].y;
        k = k + 1;
    }
    println!("{} {} {}", t.count, sy, t.points.capacity());
}
