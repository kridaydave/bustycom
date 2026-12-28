// kind = "pass"
// stdout = "2 3\n"
// exit = 0
//
// ---
// A range index read as a value is a slice place: `s[1..]` as a match
// scrutinee is matched by a slice pattern rather than refused with "borrow the
// range".
fn main() {
    let s = [1u8, 2, 3, 4, 5];
    match s[1..] {
        [a, b, ..] => println!("{} {}", a, b),
        _ => println!("short"),
    }
}
