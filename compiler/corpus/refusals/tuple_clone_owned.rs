// `Clone` on a tuple is elementwise; an element that owns something has no
// `clone` this build can call.
fn main() {
    let text = String::new();
    let pair = (text, 1u8);
    let copy = pair.clone();
    println!("{}", copy.1);
}
