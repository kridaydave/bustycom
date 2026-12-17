// kind = "pass"
// stdout = "1 5\nstarts 7\n"
// exit = 0
//
// // Slice patterns whose arms name lengths that close the type. `[first, .., last]`
// // admits every length of two or more, `[only]` admits one and `[]` admits none, so
// // the three arms leave no length uncovered and the `match` is exhaustive. The
// // checker had no notion of a length interval, so every rest pattern in an arm read
// // as a non-exhaustive `E0004` — on a program rustc compiles and runs.
// ---
fn main() {
    let items = [1, 2, 3, 4, 5];
    match &items[..] {
        [first, .., last] => println!("{} {}", first, last),
        [only] => println!("only {only}"),
        [] => println!("empty"),
    }
    let more = [7, 8];
    match &more[..] {
        [a, ..] => println!("starts {a}"),
        [] => println!("empty"),
    }
}
