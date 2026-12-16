// `ptr::read` out of a `Box`, `ptr::write` back in, and the box dropped once.
use std::ptr;
fn main() {
    let value = Box::new(String::from("boxed"));
    let raw = Box::into_raw(value);
    let read_back: String = unsafe { ptr::read(raw) };
    unsafe {
        ptr::write(raw, String::from("written"));
    }
    let again: Box<String> = unsafe { Box::from_raw(raw) };
    println!("{} {}", read_back, again);
    println!("{} {}", read_back.len(), again.len());
}
