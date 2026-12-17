// kind = "pass"
// stdout = "hello\nthere\nok\nbytes=14\nmissing=true\n"
// exit = 0
// notes = "`fs::read_to_string` reads a file whole and answers `Err` for a path that does not exist."
// ---
//
// The free function `std::fs::read_to_string`, which the writing half of this
// module already had a counterpart for. The text is written, read back, and its
// byte length printed, so a reading that lost a byte or a newline would answer a
// different number; the last line is the same call on a path nothing created,
// which is rustc's `Err` rather than a panic.
use std::fs;

const NAME: &str = "conformance-read-to-string.txt";

fn main() {
    let mut text = String::from("hello\nthere\n");
    text.push_str("ok");
    let _ = fs::write(NAME, &text);
    match fs::read_to_string(NAME) {
        Ok(read) => println!("{}", read),
        Err(_) => println!("error"),
    }
    match fs::read_to_string(NAME) {
        Ok(read) => println!("bytes={}", read.len()),
        Err(_) => println!("error"),
    }
    match fs::read_to_string("conformance-read-to-string-missing.txt") {
        Ok(_) => println!("missing=false"),
        Err(_) => println!("missing=true"),
    }
    let _ = fs::remove_file(NAME);
}
