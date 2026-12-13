// kind = "refuse"
// code = "BUSTY002"
// phrase = "the fill character `é` is not one byte"
// stdout = "\u00e9\u00e9\u00e9\u00e9ab|\n"
// exit = 0
//
// A fill character that is not one byte: rustc pads with the scalar four times
// (`ééééab`), counting columns the way it counted them for a string's width, and
// this build's padder copies one byte per column. Printing it as two bytes or two
// characters is a different line, so the shape is refused by name with the fill it
// could not hold — the sentence quotes the character, which is what makes the
// refusal about this program rather than about format specs in general.
// ---
fn main() {
    println!("{:\u{e9}>6}|", "ab");
}
