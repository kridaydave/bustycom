// kind = "refuse"
// code = "BUSTY002"
// stdout = "heap\n"
// exit = 0
//
// `{}` and `{:?}` of a `&String`. This build's format reads a built-in heap value
// by value: it views a copy of the three words and releases that copy, which frees
// the buffer the reference's owner still holds. rustc forwards through
// `Display for &T` and prints; refused by name here rather than freed twice.
// ---
fn main() {
    let s = String::from("heap");
    let r: &String = &s;
    println!("{r}");
}
