// kind = "error"
// code = "E0425"
// ---
//
// A name in an annotated pattern's type is resolved like any other written type:
// `Nope` names nothing in scope, and rustc answers `E0425` — "cannot find type
// `Nope` in this scope" — inside a tuple annotation exactly as it does after a
// single name. This build says the same, with the same code, at the same
// name (a bare `let x: Nope = 1;` is this build's `E0425` on master too).
//
// rustc's code for an unresolved name written in type position is `E0425`, not
// the `E0412` a reader might expect from "cannot find type": 1.100.1 answers
// `E0425` for both spellings, and this case pins rustc's own answer rather than
// the expected one.
fn main() {
    let (a, b): (Nope, i64) = (1, 2);
    println!("{} {}", a, b);
}
