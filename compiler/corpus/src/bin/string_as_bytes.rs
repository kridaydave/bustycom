// A `String` where `&[u8]` is wanted: `fs::write` takes `AsRef<[u8]>` in
// rustc, so an owned string is its own bytes — a view, never a copy.
use std::fs::metadata;
use std::fs::write;

pub fn main() {
    let s = String::from("from-string");
    if !write("string_as_bytes_out.txt", s).is_ok() {
        println!("write failed");
        return;
    }
    match metadata("string_as_bytes_out.txt") {
        Ok(found) => println!("written {}", found.len()),
        Err(_) => println!("stat failed"),
    }
}
