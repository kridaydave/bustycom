// kind = "pass"
// stdout = "a\u20ac 4\n"
// exit = 0
//
// `String::from_utf8_unchecked`: the constructor that takes the caller's word that the
// bytes are text. `serde_json` writes it on a buffer it has just encoded, so the only
// thing the answer has to be is the same bytes with a `String`'s length — `a€` is one
// ASCII byte and one three-byte scalar, and `4` is the byte count a constructor that
// re-derived a length from the scalars or kept the vector's capacity would miss. It is
// a separate case from `from_utf8_ok` because the unchecked path validates nothing: a
// case that ran it after a `from_utf8` call would still pass if the unchecked name were
// answered by the checked one.
// ---
fn main() {
    let bytes: Vec<u8> = vec![97, 226, 130, 172];
    let text = unsafe { String::from_utf8_unchecked(bytes) };
    println!("{} {}", text, text.len());
}
