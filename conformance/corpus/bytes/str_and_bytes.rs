// kind = "pass"
// stdout = "5 5\n104 111\nhello\n"
// exit = 0
//
// One `&str` and one `&[u8]` over the same bytes, so both emissions are exercised
// in one program: the `&str` is NUL-terminated so `%s` can print it, and the byte
// literal's array is exactly its five bytes. Both lengths are five.
// ---
static TEXT: &str = "hello";
static BYTES: &[u8] = b"hello";

fn main() {
    println!("{} {}", TEXT.len(), BYTES.len());
    println!("{} {}", BYTES[0], BYTES[4]);
    println!("{}", TEXT);
}
