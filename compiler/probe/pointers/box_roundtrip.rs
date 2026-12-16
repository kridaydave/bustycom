// A `Box` taken apart into a raw pointer, read out, written back and dropped once.
use std::ptr;
fn main() {
    let value = Box::new(String::from("boxed"));
    let raw = Box::into_raw(value);
    let read_back: String = unsafe { ptr::read(raw) };
    unsafe {
        ptr::write(raw, String::from("written"));
    }
    let again: Box<String> = unsafe { Box::from_raw(raw) };
    println!("{} {}", read_back, (*again).len());
    println!("{}", read_back.len());
}
