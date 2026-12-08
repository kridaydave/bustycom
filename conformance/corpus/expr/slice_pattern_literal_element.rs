// kind = "refuse"
// code = "BUSTY002"
// stdout = "matched\n"
// exit = 0
//
// A literal inside a slice pattern: rustc compares the element and matches. This
// build's slice pattern is a length test plus index reads, with no element test in
// it, so the shape is refused by name rather than matching on the length alone.
// ---
fn main() {
    let data = [0i64, 5];
    let s: &[i64] = &data[..];
    match s {
        [0, ..] => println!("matched"),
        _ => println!("other"),
    }
}
