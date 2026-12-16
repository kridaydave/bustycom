// `slice::from_raw_parts` over a `Vec`'s buffer, read but never outliving it.
use std::slice;
fn main() {
    let v = vec![1, 2, 3, 4];
    let pointer = v.as_ptr();
    let view: &[i32] = unsafe { slice::from_raw_parts(pointer, v.len()) };
    let total: i32 = view.iter().sum();
    println!("{} {} {}", view.len(), total, view[2]);
    let bytes: &[u8] = unsafe { slice::from_raw_parts(b"abc".as_ptr(), 3) };
    println!("{} {}", bytes.len(), bytes[1]);
}
