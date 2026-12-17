// kind = "pass"
// stdout = "2 98 3 3\n"
// exit = 0
//
// `as` applies the unsizing coercions: a byte string is a `&[u8; N]` and a named
// array's reference is one too, so each is the slice of its own bytes — the
// address the reference already holds beside the length the array's type fixes.
// rustc prints the same four answers, and `memchr`, `csv-core` and `zmij` read
// their haystacks through this cast.
// ---
fn main() {
    let bytes = b"ab" as &[u8];
    let named = [1u8, 2, 3];
    let slice = &named as &[u8];
    println!("{} {} {} {}", bytes.len(), bytes[1], slice.len(), slice[2]);
}
