// kind = "refuse"
// code = "BUSTY002"
// stdout = "2\n"
// exit = 0
//
// A chain ending in `count` over a sequence whose element owns a buffer. rustc
// counts the two items without ever moving one; this build's item is the string
// itself, read out of the vector as a copy of its header, so the same chain is
// refused by name rather than lowered into a second owner.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("c")];
    println!("{}", v.iter().map(|s| s.len()).count());
}
