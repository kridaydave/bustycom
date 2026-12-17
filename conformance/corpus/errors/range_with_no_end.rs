// kind = "error"
// code = "E0586"
//
// ---
// `0..=` promises an end and names none: rustc's `E0586` "inclusive range with no
// end", which asks for `0..` instead. The open range it was probably meant to be
// is a range this build reads (`pattern/range_through_reference.rs`), so the two
// spellings are now one keystroke apart and the actor that reads the diagnostic is
// the author.
//
// rustc points at the bounds; this build points at the pattern, which is the span
// the range carries. The code is what this case holds.
fn main() {
    let x: u8 = 5;
    match x {
        0..= => println!("matched"),
        _ => println!("other"),
    }
}
