// kind = "pass"
// stdout = "'HeLLo'\n5\ntrue\nSome(\"HeLLo  \")\n"
// exit = 0
//
// `String`'s own methods are a handful; every other name written on one is
// `str`'s, which rustc reaches through the `Deref` impl `String` has, whose
// target is `str`. `String` is a builtin type here, so no impl row states that step:
// `s.trim()` and `s.strip_prefix(..)` were `E0599` while `s.len()` worked,
// which is a build that answers the string and never the text it holds.
//
// The four lines are one per step: `trim` is `str`'s, `len` is the string's
// (three words, a different answer from the text's would be), `starts_with` is
// `str`'s, and `strip_prefix` hands back a `&str` view of the same buffer
// rather than a copy. A build that resolved all four on `String` cannot print
// this, and one that resolved `len` on `str` would print 5 for the untrimmed
// text as well.
// ---
fn main() {
    let s = String::from("  HeLLo  ");
    println!("'{}'", s.trim());
    println!("{}", s.trim().len());
    println!("{}", s.starts_with("  H"));
    println!("{:?}", s.strip_prefix("  "));
}
