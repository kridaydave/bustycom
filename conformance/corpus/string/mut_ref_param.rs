// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `&mut String` as a parameter is a reference to the `String` itself, so a method
// that writes through it reaches the caller's buffer. (A bare `&mut s` with no
// expected type is still refused by name; see
// `refusals/ref_string_mut_untyped.rs`.)
// ---
fn add_suffix(s: &mut String) {
    s.push_str("!");
}

fn main() {
    let mut s = String::from("a");
    add_suffix(&mut s);
    println!("{}", s.len());
}
