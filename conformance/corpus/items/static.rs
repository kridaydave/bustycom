// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A module-level `static`: a value with a place, read through an index.
// ---
static S: [u8; 2] = [4, 5];

fn main() {
    println!("{}", S[0]);
}
