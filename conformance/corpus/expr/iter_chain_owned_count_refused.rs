// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A chain ending in `count` over a sequence whose element owns a buffer: rustc
// counts the two items without ever moving one, and this build hands the closure
// the same `&String`, so nothing is copied out of the vector and nothing is
// released twice. The file's name is historical: the value item forced a refusal
// here.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("c")];
    println!("{}", v.iter().map(|s| s.len()).count());
}
