// kind = "pass"
// stdout = "  x|x  | x |\n"
// exit = 0
//
// A width on a `char`: rustc pads the character itself — right, left and centred —
// and this build now does the same, because `Display for char` pads the scalar's
// UTF-8 through the formatter and the scalar's bytes reach the string leaf that
// already carries width, fill and alignment. The case kept its path from the
// refusal it used to be, because a corpus case is compared as a path.
// ---
fn main() {
    println!("{:>3}|{:<3}|{:^3}|", 'x', 'x', 'x');
}
