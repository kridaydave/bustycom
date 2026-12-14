// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// `cloned` over a sequence whose element owns a buffer. rustc's item is
// `&String` and its `cloned` makes one more `String`; this build's item is the
// string itself, so the step would hand the loop a second owner of the same
// buffer. Refused by name, on a program rustc runs.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("a")];
    println!("{}", v.iter().cloned().count());
}
