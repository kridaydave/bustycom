// kind = "pass"
// stdout = "'a'\n'\\''\n'\\\\'\n'\\n'\n'\\r'\n'\\t'\n'\\0'\n'\\u{7f}'\n'\\u{80}'\n'\\u{10ffff}'\n'\\u{301}'\n'é'\n'\"'\n('a', '\\n')\nSome('\\'')\n['a', '\\\\', '\\u{10ffff}']\n['a'] ['a'] ['a'] ['a']\n\"a'\\\"\\n\\u{7f}\\u{80}\\u{10ffff}\\u{301}é\"\n\"a'\\\"\\u{301}é\"\n"
// exit = 0
//
// `{:?}` of a `char`: rustc's `Debug for char` writes the quotes and the escapes
// itself, so the scalar reaches a leaf rather than a user impl. The escape set is the
// string leaf's with one character swapped — `\'` is escaped here and `\"` is not,
// the mirror image of a `Debug` for `str` (the last two lines show both sides: a
// string keeps `'` and quotes its `"`). `\u{10ffff}` is the longest escape, which is
// what the leaf's buffer is sized from, and neither form pads, so `{:5?}` of `'a'` is
// `'a'` whatever the flags say — `Debug` for `char` hands the formatter nothing to
// pad.
// ---
fn main() {
    println!("{:?}", 'a');
    println!("{:?}", '\'');
    println!("{:?}", '\\');
    println!("{:?}", '\n');
    println!("{:?}", '\r');
    println!("{:?}", '\t');
    println!("{:?}", '\0');
    println!("{:?}", '\u{7f}');
    println!("{:?}", '\u{80}');
    println!("{:?}", '\u{10ffff}');
    println!("{:?}", '\u{301}');
    println!("{:?}", 'é');
    println!("{:?}", '"');
    println!("{:?}", ('a', '\n'));
    println!("{:?}", Some('\''));
    println!("{:?}", vec!['a', '\\', '\u{10ffff}']);
    println!("[{:5?}] [{:05?}] [{:.0?}] [{:*^7?}]", 'a', 'a', 'a', 'a');
    println!("{:?}", "a'\"\n\u{7f}\u{80}\u{10ffff}\u{301}é");
    let s = String::from("a'\"\u{301}é");
    println!("{:?}", s);
}
