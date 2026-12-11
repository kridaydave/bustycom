// `str::from_utf8_unchecked` in both its homes: the bytes are handed back as
// text with no validation, core's and std's spellings alike.
pub fn main() {
    let arr = [104u8, 105, 32, 116, 104, 101, 114, 101];
    let a = unsafe { core::str::from_utf8_unchecked(&arr) };
    println!("{}", a);
    let b = unsafe { std::str::from_utf8_unchecked(&arr) };
    println!("{}", b);
    println!("{}", a.len());
}
