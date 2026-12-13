// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// `swap` on its own. This program pushes and reads a length and nothing else, so
// the only statement in its module that can go out of bounds is the `swap`: a
// build whose `swap` does not declare the out-of-bounds panic fails to link here
// (`undefined reference to busty_panic_index`) while the case it was split out of
// still compiles, because that one indexes and supplies the helper anyway.
// ---
fn main() {
    let mut pair: Vec<u32> = Vec::new();
    pair.push(1);
    pair.push(2);
    pair.swap(1, 0);
    println!("{}", pair.len());
}
