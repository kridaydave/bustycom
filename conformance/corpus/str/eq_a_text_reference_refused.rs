// kind = "error"
// code = "E0277"
//
// `a.eq(&b)` with both texts: `str::eq` takes `other: &str`, so the argument
// written as `&b` is a `&&str` and the question is `str: PartialEq<&str>`, which
// the standard library writes no impl for. rustc refuses with `can't compare `str`
// with `&str``, and this pins the code *and* the sentence.
//
// The failure this guards is the one a differential row can pin: the method was
// looked up, not found, and the refusal said `no method named `eq` found for &str
// — `E0599`, a sentence about a method rustc has. Both refused, so a verdict-only
// instrument could never see the difference.
//
// The neighbouring shapes stay accepted, and that is why this is a sentence and not
// a widening: `a.eq(b)` passes the `&str` the parameter wants, `a.eq(&*b)` is the
// same `&str`, and `a.eq(&s)` for a `String` reaches `impl PartialEq<&str> for
// String`.
// ---
fn main() {
    let a = "abc";
    let b = "abd";
    println!("{}", a.eq(&b));
}
