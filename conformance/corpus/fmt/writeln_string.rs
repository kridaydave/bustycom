// kind = "pass"
// stdout = "n=7\ntail!\nlen 9\n"
// exit = 0
//
// `writeln!` and `write!` into a `String`: rustc reaches them through
// `fmt::Write for String`, whose `write_str` appends to the buffer. This build
// takes the borrow as a `&mut String` and appends the formatted text to the
// string, so the text a program builds this way is the text rustc builds — the
// write does not replace the buffer, and what was pushed before and after it
// stays in order.
// ---
use std::fmt::Write;

fn main() {
    let mut s = String::new();
    let _ = writeln!(&mut s, "n={}", 7);
    let _ = write!(&mut s, "tail");
    s.push('!');
    println!("{}", s.as_str());
    println!("len {}", s.len());
}
