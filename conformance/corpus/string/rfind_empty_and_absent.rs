// kind = "pass"
// stdout = "3 none\n"
// exit = 0
//
// rustc's two edges: an empty pattern is found at the length (`Some(3)`), and a
// pattern that does not occur is `None`.
// ---
fn main() {
    let s = String::from("abc");
    let empty = match s.rfind("") {
        Some(i) => i,
        None => 999,
    };
    let absent = match s.rfind('Z') {
        Some(i) => i,
        None => 999,
    };
    let absent_word = match absent {
        999 => String::from("none"),
        _ => String::from("found"),
    };
    println!("{} {}", empty, absent_word);
}
