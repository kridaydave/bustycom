// kind = "pass"
// stdout = "19\n"
// exit = 0
//
// A body that mentions every item keyword inside a string literal and declares
// no item at all. The driver skips re-reading a body's text when no item keyword
// appears in it; this case is the one where the words do appear, so the re-read
// happens and must still find nothing rather than inventing an item from a
// literal — and the program must compile to the same twenty-byte length.
// ---
fn main() {
    let s = "struct fn impl enum";
    println!("{}", s.len());
}
