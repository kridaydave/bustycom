// kind = "pass"
// stdout = "10\n"
// exit = 0
//
// The box's second word is the live length, so `Box<str>::len()` is the byte count
// of the text it owns — the same length the string carried, not its capacity.
// ---
fn main() {
    let text = String::from("measure me");
    let boxed = text.into_boxed_str();
    println!("{}", boxed.len());
}
