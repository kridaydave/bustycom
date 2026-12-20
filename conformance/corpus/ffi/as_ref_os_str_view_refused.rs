// kind = "pass"
// stdout = "\"hello\"\n"
// exit = 0
//
// A `&OsStr` answered by `AsRef<OsStr>` now lives as long as the text it names,
// which is rustc's own rule: `impl AsRef<OsStr> for str` returns the unsized
// `&'a OsStr` over the very bytes the `&'a str` is. The view is that pair of words
// retyped — an address beside a length over the same UTF-8 — so no copy is made
// and nothing has to outlive the statement that asked.
//
// This row was a refusal until `OsStr` became the unsized pointee type
// (`compiler/corpus/promotions.tsv` records the move): while it owned its text the
// answer would have been a reference to a copy, which this build refuses by name
// everywhere else. The promotion is in place and the case keeps its path.
// ---
use std::ffi::OsStr;

fn view(s: &str) -> &OsStr {
    s.as_ref()
}

fn main() {
    println!("{:?}", view("hello"));
}
