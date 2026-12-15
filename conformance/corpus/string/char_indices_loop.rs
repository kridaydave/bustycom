// kind = "pass"
// stdout = "0 a\n1 \u00e9\n3 \u20ac\na\u00e9\u20ac 6 6\n"
// exit = 0
//
// `for (i, c) in s.char_indices()`: rustc's item is `(usize, char)`, and the index
// is the **byte** offset the scalar starts at — `a` at 0, `é` at 1 (two bytes),
// `€` at 3 (three bytes). A scalar counter prints 0, 1, 2 and this case fails
// there, which is the defect the shape can hide: `Chars::next` advances by the
// scalar's length, so an index read *after* the decode is the next scalar's start.
// The loop walks a `String`, so the text is read through its view and the last line
// is the same text rebuilt from the decoded scalars: a walk that consumed the
// string, or that advanced the index by one byte per scalar, prints a different
// pair of lengths.
// ---
fn main() {
    let text = String::from("aé€");
    let mut joined = String::new();
    for (i, c) in text.char_indices() {
        println!("{} {}", i, c);
        joined.push(c);
    }
    println!("{} {} {}", joined, joined.len(), text.len());
}
