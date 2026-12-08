// kind = "error"
// code = "E0004"
//
// A `match` over a slice whose arms name two lengths: rustc proves the rest
// uncovered and refuses with `E0004`. This build tests each arm's length and
// cannot prove coverage either, so it refuses the same program.
// ---
fn main() {
    let data = [1i64, 2, 3];
    let s: &[i64] = &data[..];
    match s {
        [only] => println!("one {only}"),
        [first, second, ..] => println!("{first} {second}"),
    }
}
