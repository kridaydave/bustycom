// kind = "pass"
// stdout = "Z\n\u00e9\n4\n3 4 7 \u20ac\ud83d\ude00\n226 240 128\n\u00f6 2 false\n195 10\n"
// exit = 0
// ---
// The shapes a real caller writes: the `&mut str` `encode_utf8` answers consumed
// inside the statement that made it (`[0; 4]` a temporary), read through
// `as_bytes`, handed to a `&str` parameter, appended to a `String`, formatted,
// and written through `as_bytes_mut` — and a buffer reused for a second scalar,
// whose view is the second encoding and not the first.
fn as_text(x: &str) -> String {
    String::from(x)
}

fn bytes(x: &str) -> usize {
    x.as_bytes().len()
}

fn main() {
    println!("{}", as_text('Z'.encode_utf8(&mut [0; 4])));
    println!("{}", as_text('é'.encode_utf8(&mut [0; 4])));
    println!("{}", bytes('\u{1F600}'.encode_utf8(&mut [0; 4])));

    let mut buf = [0u8; 4];
    let mut collected = String::new();
    let first = '€'.encode_utf8(&mut buf);
    let first_len = first.len();
    collected.push_str(first);
    let second = '😀'.encode_utf8(&mut buf);
    let second_len = second.len();
    collected.push_str(second);
    println!("{} {} {} {}", first_len, second_len, collected.len(), collected);
    println!("{} {} {}", collected.as_bytes()[0], collected.as_bytes()[3], collected.as_bytes()[6]);

    let mut slot = [0u8; 4];
    let view = 'ö'.encode_utf8(&mut slot);
    println!("{} {} {}", view, view.len(), view.is_char_boundary(1));
    let raw = unsafe { view.as_bytes_mut() };
    raw[1] = b'\n';
    println!("{} {}", slot[0], slot[1]);
}
