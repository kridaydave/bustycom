// kind = "pass"
// stdout = "3\n70\n"
// exit = 0
// ---
// An array of structs, read through an index and then a field.
struct Point {
    x: i32,
    y: i32,
}

fn main() {
    let points = [Point { x: 1, y: 2 }, Point { x: 30, y: 40 }];
    let mut i = 0;
    while i < 2 {
        println!("{}", points[i].x + points[i].y);
        i = i + 1;
    }
}
