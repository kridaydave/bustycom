// kind = "pass"
// stdout = "\"\\u{1}\"\n\"a\\tb\\nc\\rd\"\n\"q\\\"\\\\t\"\n\"\\0\"\n\"\\u{1f}\\u{7f}\"\n"
// exit = 0
//
// `{:?}` of a `str` escapes the control characters, the quote and the
// backslash, and spells a NUL `\0` — the set rustc's `escape_debug` writes.
// Every byte here is ASCII, so this pins the escaping path itself: the width,
// precision and non-ASCII rules of that path belong to the format-specifier
// work, and the runtime leaf that will carry them is checked over every scalar
// value in `handoffs/TBE-318/review/unicode.c`.
// ---
fn main() {
    println!("{:?}", "\u{1}");
    println!("{:?}", "a\tb\nc\rd");
    println!("{:?}", "q\"\\t");
    println!("{:?}", "\0");
    println!("{:?}", "\u{1f}\u{7f}");
}
