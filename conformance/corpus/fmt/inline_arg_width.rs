// kind = "pass"
// stdout = "   42|\n42   |\n--42--\n"
// exit = 0
//
// An inline format argument with a width spec: rustc pads the value, and this
// build pads it to the same bytes — right by default for a number, left where
// the placeholder names `<`, and centred where it names `^`. This case refused
// by name until the spec reached the leaf, and it kept its path so the
// promotion reads as one case changing its verdict rather than one case deleting
// another.
// ---
fn main() {
    let n = 42i64;
    println!("{n:>5}|");
    println!("{n:<5}|");
    println!("{n:-^6}");
}
