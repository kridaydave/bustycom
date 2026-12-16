// A `Cow<str>` compared with the text it answers, in both directions.
use std::borrow::Cow;

fn main() {
    let borrowed: Cow<str> = Cow::Borrowed("hello");
    let owned = String::from_utf8_lossy(&[0x41, 0xFF]);
    let text = String::from("hello");
    println!("{} {}", borrowed == "hello", "hello" == borrowed);
    println!("{} {}", borrowed != "hell", "hell" != borrowed);
    println!("{} {}", owned == "A\u{FFFD}", "A\u{FFFD}" == owned);
    println!("{} {}", borrowed == text, text == borrowed);
    println!("{} {}", borrowed == borrowed.clone(), owned != borrowed);
    println!("{} {}", String::from_utf8_lossy(b"hi") == "hi", String::from_utf8_lossy(b"hel") == "hello");
}
