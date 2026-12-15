// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A chain over a sequence of values that own a buffer: rustc hands the closure a
// `&String`, and so does this build now that the item of a chain over a borrowed
// sequence is the reference — `s.len()` reads the string where the vector holds it
// and no header is copied out, which is what made a value item refuse this program
// (two owners of one buffer, a double free if it had been lowered). The file's name
// is historical.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("a"), String::from("bb")];
    println!("{}", v.iter().map(|s| s.len()).sum::<usize>());
}
