// kind = "pass"
// stdout = "true 0\n"
// exit = 0
//
// `String::default()` is the empty string — `is_empty()` is true and `len()` is 0.
// ---
fn main() {
    let s: String = String::default();
    println!("{} {}", s.is_empty(), s.len());
}
