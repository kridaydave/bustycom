// kind = "pass"
// stdout = "Some((2, 98))\nNone\nNone\n"
// exit = 0
// ---
// A chain bound to a name is the vector this build materialises it into, so
// assigning another chain over the same name writes one iterator value over
// another — `let mut bytes = s.bytes().enumerate();` then `bytes = …` again,
// which is proc-macro2's byte-string lexer.
fn first_byte_after_backslash(s: &str) -> Option<(usize, u8)> {
    let mut bytes = s.bytes().enumerate();
    while let Some((offset, b)) = bytes.next() {
        if b == b'\\' {
            match bytes.next() {
                Some(pair) => return Some(pair),
                None => return None,
            }
        }
        if b == b'"' {
            bytes = s.bytes().enumerate();
            let _ = offset;
        }
    }
    None
}

fn main() {
    println!("{:?}", first_byte_after_backslash("a\\b"));
    println!("{:?}", first_byte_after_backslash("\\"));
    println!("{:?}", first_byte_after_backslash("none"));
}
