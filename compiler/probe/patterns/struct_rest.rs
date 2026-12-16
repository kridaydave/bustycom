// Struct patterns: shorthand fields, renamed fields, `..` for the rest.
struct Point {
    x: i32,
    y: i32,
    name: &'static str,
}
fn main() {
    let p = Point { x: 3, y: 4, name: "p" };
    let Point { x, y, .. } = p;
    println!("{} {}", x, y);
    match p {
        Point { name: "origin", .. } => println!("origin"),
        Point { name: label, x: 3, .. } => println!("three at {label}"),
        Point { x: 0, y: 0, .. } => println!("zero"),
        _ => println!("elsewhere"),
    }
    match p {
        Point { x: 0, y: 0, .. } => println!("zero"),
        Point { x: 3, name: label, .. } => println!("three at {label}"),
        _ => println!("elsewhere"),
    }
}
