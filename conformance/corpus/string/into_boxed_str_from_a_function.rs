// kind = "pass"
// stdout = "8 returned\n"
// exit = 0
//
// The box crosses a return: a body builds the string, moves its buffer into a
// `Box<str>`, and the caller reads the length and the text from the value it got.
// ---
fn build() -> Box<str> {
    let text = String::from("returned");
    text.into_boxed_str()
}

fn main() {
    let boxed = build();
    println!("{} {}", boxed.len(), boxed);
}
