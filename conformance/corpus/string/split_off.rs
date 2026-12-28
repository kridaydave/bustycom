// kind = "pass"
// stdout = "123 abc\n"
// exit = 0
//
// `String::split_off` copies the suffix out and truncates the receiver
// ---
fn main() {
    let mut digits = String::from("123abc");
    let suffix = digits.split_off(3);
    println!("{} {}", digits, suffix);
}
