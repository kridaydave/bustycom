// Slicing a `String` at a character boundary: bytes and chars disagree on purpose.
fn main() {
    let s = String::from("héllo");
    println!("{} {}", s.len(), s.chars().count());
    let head = &s[0..1];
    println!("{head}");
    let (at, _) = s.char_indices().nth(1).unwrap();
    let tail = &s[at..];
    println!("{} {}", at, tail);
    println!("{} {}", s.is_char_boundary(2), s.is_char_boundary(3));
    println!("{}", &s[..]);
}
