// kind = "pass"
// stdout = "hello a-b\n"
// exit = 0
//
// A macro inside a `static` and inside a `const` initialiser, where the fold is
// the value: both spellings have to agree with rustc's text. This is also the
// shape the item-at-a-time parse used to move — a retained invocation's tokens
// carry a span from `proc_macro2`'s process-wide map, so the second parse of one
// file placed them elsewhere — and the tree this front end reports must be one
// tree however many times the file is parsed.
// ---
static TEXT: &str = concat!("he", "llo");
const WORDS: &str = concat!("a", "-", "b");

fn main() {
    println!("{} {}", TEXT, WORDS);
}
