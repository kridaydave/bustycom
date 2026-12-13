// kind = "pass"
// stdout = "  x|x  | x |\n"
// exit = 0
//
// A width on a `char`: rustc pads the character itself — right, left and centred —
// and this build pads the scalar through the formatter's own char leaf, so the
// three flags reach one leaf and print what rustc prints. This row was written as
// a `BUSTY002` refusal while the spec'd `char` had no leaf; #418 gave it one, so
// the refusal outgrew the compiler and is promoted here, value and exit unchanged.
// ---
fn main() {
    println!("{:>3}|{:<3}|{:^3}|", 'x', 'x', 'x');
}
