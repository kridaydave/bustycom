// kind = "pass"
// stdout = "some\ndone\n"
// exit = 0
//
// `[..]`: a rest with no elements before it, which matches every length. It is
// irrefutable, so a `let` may bind it, and it covers a whole slice in a `match` —
// the arm after `[]` makes the pair exhaustive.
// ---
fn main() {
    let data = [1i64, 2, 3];
    let s: &[i64] = &data[..];
    match s {
        [] => println!("empty"),
        [..] => println!("some"),
    }
    let [..] = s;
    println!("done");
}
