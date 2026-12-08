// kind = "refuse"
// stdout = "2\n"
// exit = 0
// code = "BUSTY002"
//
// `&mut String` as a parameter: rustc's type is a reference to the `String`, and
// this build has no reference to a built-in type that owns a buffer — a `&String`
// read is its `&str` view, and a write through one is not a shape it has.
// ---
fn add_suffix(s: &mut String) {
    s.push_str("!");
}

fn main() {
    let mut s = String::from("a");
    add_suffix(&mut s);
    println!("{}", s.len());
}
