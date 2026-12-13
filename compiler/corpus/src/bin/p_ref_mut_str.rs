// A `&mut str` end to end: the parameter is that type, a `&mut String` reborrowed at
// it writes into the owner's own buffer, and the bytes go through `str::as_bytes_mut`
// — rustc's `DerefMut` for `String` and the one hole a `&mut str` is written through.
// Refused by name where the parameter was written until `str` became a type.
fn take(x: &mut str) {
    let bytes: &mut [u8] = unsafe { x.as_bytes_mut() };
    bytes[0] = b'X';
}

pub fn main() {
    let mut s = String::from("abc");
    take(&mut s);
    println!("{}", s);
    println!("{}", s.len());
}
