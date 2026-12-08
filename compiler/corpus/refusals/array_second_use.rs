// A second use of an array of structs: `[P; N]` is not `Copy`, and the first use
// moved it.
struct Point {
    x: i32,
}

fn main() {
    let points = [Point { x: 1 }];
    let first = points;
    let second = points;
    println!("{}", first[0].x + second[0].x);
}
