// kind = "pass"
// stdout = "98 3\n50\n3 34\n0\n4\n"
// exit = 0
//
// A byte-string literal is `&[u8; N]`: an index and a length are the array's, a
// `*` over one is the array itself, which is how a `const` reads a byte table it
// holds, and `b'x'` is a `u8` the program wrote as a byte.
// ---
const DIGITS: [u8; 4] = *b"0123";

fn main() {
    let x = b"abc";
    println!("{} {}", x[1], x.len());
    let zero = 2u8 + b'0';
    println!("{}", zero);
    let raw = br#"a"b"#;
    println!("{} {}", raw.len(), raw[1]);
    let empty = b"";
    println!("{}", empty.len());
    println!("{}", DIGITS.len());
}
