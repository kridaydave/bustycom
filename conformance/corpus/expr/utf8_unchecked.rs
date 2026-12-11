// kind = "pass"
// stdout = "hi there\nhi there\n"
// exit = 0
//
// `str::from_utf8_unchecked`, core's and std's spellings: the bytes are handed
// back as text with no validation, inside the `unsafe` block the signature asks
// for.
// ---
pub fn main() {
    let arr = [104u8, 105, 32, 116, 104, 101, 114, 101];
    println!("{}", unsafe { core::str::from_utf8_unchecked(&arr) });
    println!("{}", unsafe { std::str::from_utf8_unchecked(&arr) });
}
