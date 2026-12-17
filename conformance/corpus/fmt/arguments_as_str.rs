// kind = "pass"
// stdout = "Some(\"lit\")\nNone\nSome(\"\")\nSome(\"{}\")\nNone\n"
// exit = 0
// ---
//
// `core::fmt::Arguments::as_str`: the format string itself when the call
// substituted no argument, and `None` when it did. `anyhow!`'s `format_err`
// branches on exactly this to tell `anyhow!("literal")` — whose message is a
// `&'static str` — from `anyhow!("interpolate {var}")`, whose message is a
// `String`, so an accessor that always answered `Some` or always `None` would
// type-check and pick the wrong payload.
//
// The five rows are the two halves of the rule. A literal, the empty format
// string and `{{}}` carry no substitution, and the third answers the *unescaped*
// text — `Some("{}")`, which is what rustc prints; `{}` of a value and a literal
// with a placeholder between its pieces carry one and answer `None`. This build's
// `Arguments` has already formatted its text, so the fact is carried beside it
// rather than read from the pieces.
use core::fmt::Arguments;

fn show(a: Arguments) {
    println!("{:?}", a.as_str());
}

fn main() {
    show(format_args!("lit"));
    let x = 7;
    show(format_args!("{}", x));
    show(format_args!(""));
    show(format_args!("{{}}"));
    show(format_args!("a{}-b", x));
}
