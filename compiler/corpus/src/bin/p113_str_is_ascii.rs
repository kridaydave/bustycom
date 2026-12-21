//! `str::is_ascii` / `String::is_ascii`: every byte below 0x80 — the test rustc
//! declares on `[u8]` and reaches through the text, answered here as the same
//! byte-slice kernel so there is one walk and one answer.

fn literal() -> bool {
    "abc".is_ascii()
}

fn borrowed(text: &str) -> bool {
    text.is_ascii()
}

fn owned(text: String) -> bool {
    text.is_ascii()
}

fn inside(vector: &[String]) -> bool {
    let first = &vector[0];
    first.is_ascii()
}

fn main() {
    println!("literal {}", literal());
    println!("borrowed {}", borrowed("hello"));
    // A UTF-8 `é` is two bytes above 0x7f, so the answer is false.
    println!("high {}", borrowed("caf\u{e9}"));
    println!("owned {}", owned(String::from("plain")));
    println!("owned high {}", owned(String::from("caf\u{e9}")));
    println!("empty {}", borrowed(""));
    let words = vec![String::from("zip"), String::from("caf\u{e9}")];
    println!("inside {}", inside(&words));
    println!("classes {} {} {}", 'a'.is_ascii(), '\u{e9}'.is_ascii(), 65u8.is_ascii());
    let bytes = b"ok";
    println!("bytes {}", bytes.is_ascii());
}
