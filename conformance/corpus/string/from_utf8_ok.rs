// kind = "pass"
// stdout = "h\u00e9llo 6\n[] 0\n"
// exit = 0
//
// `String::from_utf8`: the successful half. `héllo` is five scalars over six bytes, so
// the printed length is the byte count and not the scalar count — a constructor that
// moved the buffer without keeping its length, or that read the text as ASCII, answers
// a shorter string here. The empty vector is the case where a moved allocation is null:
// rustc answers an empty string rather than a null pointer, and the `[{}]` brackets show
// there is text there to print at all.
// ---
fn main() {
    let bytes: Vec<u8> = vec![104, 195, 169, 108, 108, 111];
    let text = String::from_utf8(bytes).unwrap();
    println!("{} {}", text, text.len());
    let empty = String::from_utf8(Vec::new()).unwrap();
    println!("[{}] {}", empty, empty.len());
}
