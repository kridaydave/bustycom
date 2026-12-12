// `include_str!` of a file that does not exist refuses by name (rustc's "couldn't
// read"), never an empty string or a zero-length array.
fn main() {
    let _ = include_str!("definitely_absent.txt");
}
