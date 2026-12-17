// kind = "pass"
// stdout = "hi! hi\n"
// exit = 0
//
// `String::clone(&s)`: the third container, and the one whose clone owns two
// blocks. The copy keeps the text it was taken from, so appending to the
// original must not reach it.
// ---
fn main() {
    let mut s = String::from("hi");
    let t = String::clone(&s);
    s.push('!');
    println!("{} {}", s, t);
}
