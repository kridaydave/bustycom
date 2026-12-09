// kind = "refuse"
// stdout = "3 3\n"
// exit = 0
// code = "BUSTY002"
//
// A `&String` a program *names* — a parameter, an annotation — is refused by
// name rather than answered with the `&str` view a bare `&s` reads as. The two
// are different types in rustc, and a build that hands back `&str` for a written
// `&String` would be lying about the type rather than narrowing what it
// implements. `&s` at a call site that wants `&str` keeps working; this is the
// spelling that asks for the type itself.
// ---
fn show(s: &String) -> usize {
    s.len()
}

fn main() {
    let s = String::from("hey");
    let r: &String = &s;
    println!("{} {}", show(r), r.len());
}
