// `s.trim()` where `s` is a `String` this frame owns, handed back to the caller: the
// trimmed text is a view of the string's buffer, so the answer points into a frame
// that is gone. rustc's E0515 says the same; this build names the fact it can check —
// where the borrow starts — and refuses rather than writing the pointer out.
//
// The shape only became reachable when a method call on a `String` took the `Deref`
// step to `str`: before that it was `E0599`, and after it the tail check read the
// returned `StrTrim` as a fresh value and compiled the program. A view is the borrow
// it wraps.
fn v() -> &'static str {
    let s = String::from("ab");
    s.trim()
}

fn main() {
    println!("{}", v());
}
