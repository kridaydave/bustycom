// A subslice read as a match scrutinee: `a[1..3]` is a slice place, matched by
// a slice pattern. It used to refuse with "a slice that is not borrowed (a
// range index read as a value)".
fn main() {
    let a = [1, 2, 3];
    match a[1..3] {
        [x, y] => println!("{} {}", x, y),
        _ => {}
    }
}
