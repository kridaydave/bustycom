// kind = "error"
// code = "E0308"
// ---
//
// The annotation is checked against the initialiser, not merely parsed: `(i64,
// i64)` written against `(1, 2, 3)` is a two-element tuple asked to hold a
// three-element one, rustc's `E0308` at the initialiser with the annotation named
// as the expectation.
//
// This is the case that fails if the fix is "let the annotation through": a
// parser that stopped refusing would then have to answer what the two types are
// to each other, and a build that read the pattern against its own annotation
// alone would accept this program and drop the third element. rustc's primary
// span is the initialiser, and this build reports the same one.
fn main() {
    let (a, b): (i64, i64) = (1, 2, 3);
    println!("{} {}", a, b);
}
