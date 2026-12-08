// kind = "pass"
// stdout = "1\n3\n"
// exit = 0
//
// A module-level constant: read by name, and indexed when it is an array.
// ---
const C: u8 = 1;
const TABLE: [u8; 3] = [1, 2, 3];

fn main() {
    println!("{}", C);
    println!("{}", TABLE[1] + C);
}
