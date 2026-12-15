// kind = "pass"
// stdout = "small\n"
// exit = 0
// ---
//
// `1 | 2..=3` puts a literal and a range in one arm, and both alternatives are
// patterns this build reads now: the literal names one value, the range names a
// pair of bounds, and either one matching takes the arm.
//
// This case used to be `kind = "refuse"`: ranges were not implemented at all, so
// the arm was refused by naming the alternative the build could not read rather
// than accepting the literal half and dropping the range. The range landing is what
// promoted it, and the promotion is the record — an or-pattern over a literal and a
// range is now a program this build compiles and runs the same as rustc.
fn main() {
    let n = 3;
    match n {
        1 | 2..=3 => println!("small"),
        _ => println!("other"),
    }
}
