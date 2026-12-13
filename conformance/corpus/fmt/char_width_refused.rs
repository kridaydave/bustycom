// kind = "pass"
// stdout = "  x|x  | x |\n"
// exit = 0
//
// A width on a `char`: rustc pads the character itself — right, left and centred —
// and this build lays the same bytes, because the character leaf now carries a
// spec's width the way the string and integer leaves do. The case kept its path
// from the refusal it used to be (a corpus case is compared as a path, and a
// rename reads as a deletion), and the three alignments are what the promotion
// pins: a leaf that honoured a width but always on the right would print
// `  x|  x|  x|`, and this row would say so.
// ---
fn main() {
    println!("{:>3}|{:<3}|{:^3}|", 'x', 'x', 'x');
}
