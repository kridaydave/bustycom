// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `rfind` is `find` from the end: the last occurrence of `X` in `"aXbXc"` is at
// byte 3, not the first at byte 1.
// ---
fn main() {
    let s = String::from("aXbXc");
    match s.rfind('X') {
        Some(i) => println!("{}", i),
        None => println!("none"),
    }
}
