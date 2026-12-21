// kind = "pass"
// stdout = "90\n"
// exit = 0
//
// The vector crosses a return: a body takes a `String` by value, moves its buffer
// into a `Vec<u8>`, and the caller reads a byte of it.
// ---
fn first_byte(text: String) -> u8 {
    let bytes = text.into_bytes();
    bytes[0]
}

fn main() {
    println!("{}", first_byte(String::from("Zebra")));
}
