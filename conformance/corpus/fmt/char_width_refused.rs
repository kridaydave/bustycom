// kind = "pass"
// stdout = "  x|x  | x |\n"
// exit = 0
//
// A width on a `char`: rustc pads the character itself — right, left and centred —
// and so does this build now. The case was written as a refusal (`BUSTY002`, both
// arms emitting the same sentence) and `fmt` outgrew it: the character leaf prints
// a scalar with a width of its own, so the row is the printed value. It keeps its
// name so the promotion reads as one record changing verdict rather than one case
// vanishing and another appearing in its place.
// ---
fn main() {
    println!("{:>3}|{:<3}|{:^3}|", 'x', 'x', 'x');
}
