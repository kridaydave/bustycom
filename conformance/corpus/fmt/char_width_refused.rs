// kind = "refuse"
// code = "BUSTY002"
// stdout = "  x|x  | x |\n"
// exit = 0
//
// A width on a `char`: rustc pads the character itself — right, left and centred —
// and this build's character leaf prints one scalar with no width of its own. The
// refusal names the construct, and the same sentence is what both arms emit, which
// is the half of this row that a printed value cannot show: a `char` padded by the
// wrong count would still be a `char`, and a `refuse` that one arm answered with a
// different diagnostic would be two compilers.
// ---
fn main() {
    println!("{:>3}|{:<3}|{:^3}|", 'x', 'x', 'x');
}
