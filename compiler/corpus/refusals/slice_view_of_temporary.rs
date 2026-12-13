// A slice view of a value the body built: `tmp` is a `String` this frame owns, and the
// view `tmp.as_bytes()` points into its buffer. Handing that back is rustc's E0515 for a
// local and E0716 for a temporary freed at the end of the statement, and this build
// names it — the view's place is a local that is not one of the caller's, which is the
// one fact the tail can check in a build with no lifetimes.
fn view(x: &[u8]) -> &[u8] {
    let tmp = String::from("body");
    tmp.as_bytes()
}

fn main() {
    let data = [0u8];
    println!("{:?}", view(&data));
}
