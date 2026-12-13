// kind = "pass"
// stdout = "Xbc\nXbc\n"
// exit = 0
// ---
// `&mut str` end to end: a `&mut String` parameter reborrowed as `&mut str`, the
// bytes written through it, and the `String` read back — rustc's `DerefMut` and
// `str::as_bytes_mut`, which is the one way a `&mut str` is written through.
// The second line is the same string borrowed shared afterwards: the write landed
// in the owner's buffer rather than in a copy.
fn shout(s: &mut String) {
    let r: &mut str = s;
    let bytes: &mut [u8] = unsafe { r.as_bytes_mut() };
    bytes[0] = b'X';
}

fn main() {
    let mut s = String::from("abc");
    shout(&mut s);
    println!("{}", s);
    let view: &str = &s;
    println!("{}", view);
}
