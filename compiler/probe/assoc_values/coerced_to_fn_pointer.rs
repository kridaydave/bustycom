// An associated function coerced to a `fn` pointer: the item's address under the
// position's own signature, for an owning receiver and a borrowed one.
use std::ffi::{OsStr, OsString};

fn main() {
    let f: fn(String) -> Box<str> = String::into_boxed_str;
    let s = String::from("hello");
    let b = f(s);
    let r: &str = &*b;
    let g: fn(&OsString) -> &OsStr = OsString::as_os_str;
    let o = OsString::from("world");
    match g(&o).to_str() {
        Some(t) => println!("{} {}", r, t),
        None => println!("none"),
    }
}
