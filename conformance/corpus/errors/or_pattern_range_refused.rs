// kind = "refuse"
// stdout = "small\n"
// exit = 0
// code = "BUSTY002"
// phrase = "a range pattern"
// ---
//
// `1 | 2..=3` puts a literal and a range in one arm. Ranges are not implemented
// at all, so the arm is refused by naming the alternative this build cannot read
// rather than accepting the literal half and dropping the range.
fn main() {
    let n = 3;
    match n {
        1 | 2..=3 => println!("small"),
        _ => println!("other"),
    }
}
