// kind = "refuse"
// stdout = "true\n"
// exit = 0
// code = "BUSTY002"
//
// The refusal beside `cow_compares_with_text.rs`, which is the pair that pins
// where this build's `Cow` comparison stops: a `Cow<str>` compares with `str`,
// `&str`, `String` and itself, and a `Cow` of anything else does not, because the
// two texts are what this build compares and a `Cow<[u8]>` has none.
//
// rustc builds and runs it (`true` here), so this is a named refusal and not a
// wrong answer: the message says the comparison is of a `Cow` whose own text is
// `str`, rather than claiming, as the impl lookup did before, that `Cow` has no
// `PartialEq` at all — which is a claim about the library and not true.
// ---
use std::borrow::Cow;

fn main() {
    let a: Cow<[u8]> = Cow::Borrowed(b"hi");
    let b = a.clone();
    println!("{}", a == b);
}
