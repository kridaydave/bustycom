// A separator that is not one byte: the walk compares one byte at a time, so a
// wider `char` would split in the wrong places rather than be refused.
fn main() {
    let sep = '.';
    let mut pieces = "a.b".split(sep);
    println!("{}", pieces.next().unwrap());
}
