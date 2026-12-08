// kind = "pass"
// stdout = "7\n3\n1\n2\n2\n"
// exit = 0
//
// Capturing a struct borrows the place, and the body reads its fields: a field
// read is not a move of the whole struct.
// ---
struct Point {
    x: i64,
    y: i64,
}

fn main() {
    let point = Point { x: 3, y: 4 };
    let sum = || point.x + point.y;
    println!("{}", sum());
    println!("{}", point.x);
    let mut counter = Point { x: 0, y: 0 };
    let mut advance = || {
        counter.x = counter.x + 1;
        counter.x
    };
    println!("{}", advance());
    println!("{}", advance());
    println!("{}", counter.x);
}
