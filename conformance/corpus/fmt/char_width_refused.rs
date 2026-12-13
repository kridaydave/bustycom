// kind = "pass"
// stdout = "  x|x  | x |\n"
// exit = 0
//
// A width on a `char`: rustc pads the character itself — right, left and centred —
// and this build's character leaf now pads it the same way, so the three fields
// print rustc's bytes. The row used to be a refusal (`BUSTY002`), recorded when
// the leaf printed one scalar with no width of its own; the leaf learned the
// width, so the refusal is promoted in place rather than left asserting a gap
// that is closed.
// ---
fn main() {
    println!("{:>3}|{:<3}|{:^3}|", 'x', 'x', 'x');
}
