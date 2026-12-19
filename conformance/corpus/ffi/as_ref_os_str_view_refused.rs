// kind = "refuse"
// stdout = "\"hello\"\n"
// exit = 0
// code = "BUSTY002"
// phrase = "this build's `OsStr` owns its text"
//
// The conversion a `&OsStr` answer would need, and this build refusing it by name.
// rustc accepts this program: `impl AsRef<OsStr> for str` returns the unsized
// `&'a OsStr` that borrows the very bytes the `&'a str` names, so the view lives
// exactly as long as its source. This build's `OsStr` is a sized struct that owns
// a `String`, so the same conversion would have to materialise a copy and answer a
// reference to it — a borrow of a temporary, which this build refuses everywhere
// else (`let o = &String::from("x");` is the same sentence). The row is here so
// that the rule stays a rule: `AsRef<OsStr>` as a *bound* compiles at every type
// rustc writes the impl for, and naming `&OsStr` as the answer type is the one
// shape that cannot be answered, because the destination owns its bytes.
//
// The corrected spellings a caller writes are `&str` (the view the bound answers
// here) and `to_owned()` for an owning `OsString`; the sentence says both.
// ---
use std::ffi::OsStr;

fn view(s: &str) -> &OsStr {
    s.as_ref()
}

fn main() {
    println!("{:?}", view("hello"));
}
