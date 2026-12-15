// kind = "pass"
// stdout = "14 9 1\nSome(15) None None\nSome(35) Some(35)\n4 2 1\n"
// exit = 0
// ---
// `char::len_utf8`, `len_utf16` and `to_digit`: the width of a scalar in each
// encoding (`U+1F600` is four bytes and two words, `U+e9` two and one) and the
// radix table, with `None` for a scalar no radix admits — `g` is not a hex digit
// and `7` is not binary. The radix ceiling is `radix - 1`: `z` is 35 in 36.
fn main() {

    let scalars = ['a', 'Z', '7', '\u{e9}', '\u{4e2d}', '\u{1F600}', '\u{7f}', '\u{0}'];
    let mut u8len = 0u32;
    let mut u16len = 0u32;
    let mut digits = 0u32;
    let mut i = 0usize;
    while i < scalars.len() {
        let c = scalars[i];
        u8len += c.len_utf8() as u32;
        u16len += c.len_utf16() as u32;
        if c.to_digit(10).is_some() {
            digits += 1;
        }
        i += 1;
    }
    println!("{} {} {}", u8len, u16len, digits);
    println!("{:?} {:?} {:?}", 'f'.to_digit(16), 'g'.to_digit(16), '7'.to_digit(2));
    println!("{:?} {:?}", 'z'.to_digit(36), 'Z'.to_digit(36));
    println!("{} {} {}", '\u{1F600}'.len_utf8(), '\u{1F600}'.len_utf16(), 'x'.len_utf16());
}
