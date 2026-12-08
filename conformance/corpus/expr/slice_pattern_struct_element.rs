// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// A slice pattern over elements that are not scalars. rustc binds `&Point` and
// reads the field; this build's slice pattern binds its elements by value, which
// for a struct would move it out of a borrowed slice, so the shape is refused by
// name.
// ---
struct Point {
    n: i64,
}

fn main() {
    let points = [Point { n: 3 }];
    let s: &[Point] = &points[..];
    match s {
        [first, ..] => println!("{}", first.n),
        _ => println!("none"),
    }
}
