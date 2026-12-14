// kind = "refuse"
// code = "BUSTY002"
// stdout = "2\n"
// exit = 0
//
// A chain whose `map` borrows from the element. rustc hands the closure a
// `&String`, so `s.as_str()` is a `&str` into the vector's own buffer and the
// chain counts two items. This build's item is the string itself, read out of a
// borrowed sequence as a copy of its header; the borrow would name a buffer the
// vector still owns, so the chain is refused by name rather than lowered into a
// second owner.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("ab"), String::from("cde")];
    println!("{}", v.iter().map(|s| s.as_str()).count());
}
