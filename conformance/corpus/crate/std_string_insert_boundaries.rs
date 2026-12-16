// kind = "pass"
// stdout = "-heXllo!\nz\nA\u00e9llo. 7\na\u4e16b 5\nx\ud83d\ude00 5\n"
// exit = 0
//
// `String::insert(at, c)` moves the bytes from `at` right by the scalar's width and
// writes the scalar into the hole it opened. The offsets here are the ones a
// width-blind implementation gets wrong: the string's own start, its end (an empty
// hole at the end is a push), an offset in the middle of ASCII, and offsets that
// neighbour a two-, three- and four-byte character. Each row prints the byte length
// beside the text, so a tail moved by the wrong count shows as a length the text
// does not have.
// ---
fn main() {
    let mut s = String::from("hello");
    s.insert(0, '-');
    s.insert(6, '!');
    s.insert(3, 'X');
    println!("{}", s);
    let mut e = String::new();
    e.insert(0, 'z');
    println!("{}", e);
    let mut u = String::from("\u{e9}llo");
    u.insert(0, 'A');
    let end = u.len();
    u.insert(end, '.');
    println!("{} {}", u, u.len());
    let mut w = String::from("ab");
    w.insert(1, '\u{4e16}');
    println!("{} {}", w, w.len());
    let mut q = String::from("x");
    q.insert(1, '\u{1F600}');
    println!("{} {}", q, q.len());
}
