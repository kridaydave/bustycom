// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// A chain over a sequence of values that own a buffer. rustc hands the closure a
// `&String`; this build's item is the value, so `v.iter().map(|s| s.len())` would
// read a copy of the header out of the vector and the loop would release it —
// two owners of one buffer, which aborted with a double free. The chain is
// refused by name instead, and the program is one rustc runs.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("a"), String::from("bb")];
    println!("{}", v.iter().map(|s| s.len()).sum::<usize>());
}
