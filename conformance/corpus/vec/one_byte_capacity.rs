// kind = "pass"
// stdout = "8\n4\n8\n"
// exit = 0
//
// The smallest non-zero capacity depends on the element's size: eight elements
// when an element is one byte, four for anything up to 1,024 bytes (`std`'s
// `MIN_NON_ZERO_CAP`). A fixed four would differ from rustc here on the first push
// and nowhere else.
// ---
fn main() {
    let mut bytes: Vec<u8> = Vec::new();
    bytes.push(1);
    println!("{}", bytes.capacity());
    let mut words: Vec<i64> = Vec::new();
    words.push(1);
    println!("{}", words.capacity());
    let mut flags: Vec<bool> = Vec::new();
    flags.push(true);
    println!("{}", flags.capacity());
}
