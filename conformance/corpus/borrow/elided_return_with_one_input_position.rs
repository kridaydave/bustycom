// kind = "pass"
// stdout = "ab\nab\n"
// exit = 0
//
// The two shapes rustc's elision rule does accept, beside the two E0106 rows:
//
// * `fn one<'a>(x: &'a str) -> &str` — exactly one input lifetime position, so the
//   elided return is that one. This is `Deref::deref`'s shape and every accessor
//   written the same way.
// * `fn written<'a>(x: &'a str, y: &str) -> &'a str` — two positions and the return
//   says which of them it means, so the elision question does not arise.
//
// A refusal that counted positions without asking whether the return wrote a lifetime
// would refuse the second of these, so it is here rather than folded into the first.
// ---
fn one<'a>(x: &'a str) -> &str {
    x
}

fn written<'a>(x: &'a str, y: &str) -> &'a str {
    let _ = y;
    x
}

fn main() {
    let s = String::from("ab");
    println!("{}", one(&s));
    println!("{}", written(&s, "zz"));
}
