//! `OsString::into_string`: the buffer handed to the caller as a `String`, and
//! the `Err` arm carrying the `OsString` back where the bytes are not UTF-8.

use std::ffi::OsString;

fn owned(text: &str) -> OsString {
    OsString::from(text)
}

fn taken(value: OsString) -> String {
    match value.into_string() {
        Ok(text) => text,
        Err(_) => String::from("not utf8"),
    }
}

fn narrowed(value: OsString) -> Result<usize, String> {
    let text = value.into_string().map_err(|_| String::from("bad"))?;
    Ok(text.len())
}

fn main() {
    println!("taken {}", taken(owned("hello")));
    match narrowed(owned("four")) {
        Ok(length) => println!("narrowed {}", length),
        Err(error) => println!("narrowed err {}", error),
    }
    let empty = OsString::new();
    println!("empty {}", taken(empty));
    let pushed = {
        let mut value = OsString::from("a");
        value.push("bc");
        value
    };
    println!("pushed {}", taken(pushed));
}
