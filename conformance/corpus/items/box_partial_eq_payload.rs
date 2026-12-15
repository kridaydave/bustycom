// kind = "pass"
// stdout = "true false false\ntrue false\ntrue false\n5 true\n"
// exit = 0
//
// `Box<T>`'s own `PartialEq`: the boxes compare their pointees, so two boxes of
// equal values are equal and two of different values are not — the second word of
// every line is what tells a pointee comparison from a comparison of the two
// addresses, which would answer `false` for two equal boxes on every line.
//
// The `String` line compares through the boxes' storage, not through copies of the
// headers: a copy of a header would be a second owner the comparison frees, and the
// next line's boxes would read freed text. The struct line is a type's own
// `PartialEq` impl reached one dereference in.
//
// The last line reads `a` again after comparing it: a comparison borrows, so
// neither box is moved by being looked at.
// ---
#[derive(PartialEq)]
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let a = Box::new(5_i64);
    let b = Box::new(5_i64);
    let c = Box::new(6_i64);
    println!("{} {} {}", a == b, a == c, a != b);
    let s = Box::new(String::from("heap"));
    let t = Box::new(String::from("heap"));
    let u = Box::new(String::from("other"));
    println!("{} {}", s == t, s == u);
    let p = Box::new(Point { x: 1, y: 2 });
    let q = Box::new(Point { x: 1, y: 2 });
    let r = Box::new(Point { x: 1, y: 3 });
    println!("{} {}", p == q, p == r);
    println!("{} {}", *a, a == b);
}
