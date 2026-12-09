// A byte-string literal is `&[u8; N]`, exactly as rustc's: an index and a length
// are the array's, `*` over one is the array itself, and a `const` reads a byte
// table it holds. `b'x'` is a `u8` written as a byte, and a raw `br#"…"#` carries
// the quotes it is written with.
//
// itoa builds `DEC_DIGITS_LUT` this way and reads it a digit pair at a time.

const DIGITS: [u8; 20] = *b"01234567890123456789";

fn digit(index: usize) -> u8 {
    DIGITS[index]
}

fn pair(index: usize) -> u16 {
    DIGITS[index] as u16 * 10u16 + DIGITS[index + 1] as u16
}

fn bump(mut value: u8) -> u8 {
    value = value + b'0';
    value
}

fn count(bytes: &[u8; 4]) -> usize {
    bytes.len()
}

fn main() {
    println!("{} {}", digit(0), digit(9));
    println!("{} {}", pair(0), pair(7));
    println!("{}", b'0');

    let ascii = b"ascii";
    println!("{} {} {}", ascii.len(), ascii[0], ascii[4]);

    let raw = br#"say "hi""#;
    println!("{} {}", raw.len(), raw[4]);

    let empty = b"";
    println!("{}", empty.len());

    let mut value = 5u8;
    value = bump(value);
    value = value + b'.';
    println!("{}", value);
}
