// kind = "pass"
// stdout = "false\ntrue\ntrue\n"
// exit = 0
//
// Which of two impls answers a comparison with text: the one whose trait argument
// is the operand's own spelling. `s == "text"` is `PartialEq<&str>`, and `&s ==
// borrowed` is the blanket over `PartialEq<str>`.
//
// The two bodies here disagree on purpose — one answers `true` and the other
// `false` — so a build that picks the bare-`str` impl for a `&str` operand prints
// `true` where rustc prints `false`. That is a wrong answer and not a refusal, and
// it was the first shape this change produced before the selection learned to read
// the record of which spelling each header wrote (`str` and `&str` are one `Ty`
// here, so their arguments cannot tell them apart).
//
// The last line is also the case where the two spellings differ in *subject*: the
// left side is a reference, so rustc reaches the bare-`str` impl through the
// blanket `impl<A: ?Sized, B: ?Sized> PartialEq<&B> for &A`.
// ---
struct S;

impl PartialEq<str> for S {
    fn eq(&self, _other: &str) -> bool {
        true
    }
}

impl PartialEq<&'_ str> for S {
    fn eq(&self, _other: &&str) -> bool {
        false
    }
}

fn main() {
    let s = S;
    let borrowed = "text";
    println!("{}", s == "text");
    println!("{}", s != "text");
    println!("{}", &s == borrowed);
}
