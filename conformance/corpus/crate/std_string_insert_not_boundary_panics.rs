// kind = "pass"
// stdout = "before 6\n"
// exit = 101
//
// The arm an implementation that only checks `at <= len` gets silently wrong: byte
// two of `héllo` is inside the two-byte `é`, so opening a hole there splits the
// character and the text is no longer the string it was. rustc panics on the
// boundary test alone, and the length printed before the call is the one the offset
// is compared against, so a build that accepted this offset would print `h\xe9…`
// instead of stopping.
// ---
fn main() {
    let mut s = String::from("h\u{e9}llo");
    println!("before {}", s.len());
    s.insert(2, 'x');
    println!("{}", s);
}
