// `fn view(s: &str) -> &OsStr { s.as_ref() }` — the conversion rustc answers with its
// unsized `&'a OsStr`, which borrows the very bytes the `&'a str` names. `OsStr` is
// that unsized borrow here too, so the answer is the same two words retyped: this
// program prints `"hello"` and is the replacement for the refusal the same shape
// used to be (`compiler/corpus/retirements.tsv`).
use std::ffi::OsStr;

fn view(s: &str) -> &OsStr {
    s.as_ref()
}

fn main() {
    let held = view("hello");
    println!("{:?} {}", held, held.len());
}
