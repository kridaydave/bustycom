// kind = "pass"
// stdout = "true\nfalse\ntrue\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue\ntrue\ntrue\ntrue\n"
// exit = 0
// ---
// `proc-macro2` 1.0.107, `src/fallback.rs:1219`: `chars.as_str().starts_with(|next|
// '0' <= next && next <= '7')`. rustc's `P: Pattern` is implemented for any
// `FnMut(char) -> bool`, so a closure in a `Pattern` position is a *second*
// implementation of the trait rather than something that coerces to the `&str`
// one — `starts_with`, `ends_with` and `contains` decode the boundary `char` (or
// each char in turn) and ask the predicate about it. A capturing closure is the
// same bound and reaches its environment the way any closure does.
//
// The byte offsets are the half a byte compare gets wrong: `é` is two bytes and
// `漢` three, so `ends_with` has to walk back over the continuation bytes to the
// scalar that starts the last char, and an empty text has no boundary char at
// all — which is why all three tests answer false there and `"".starts_with(..)`
// is not vacuously true.
fn main() {
    let s = "01234abc";
    println!("{}", s.starts_with(|next| '0' <= next && next <= '7'));
    println!("{}", s.ends_with(|c: char| c.is_ascii_digit()));
    println!("{}", s.contains(|c: char| c == 'c'));
    println!("{}", s.contains(|c: char| c == 'z'));
    println!("{}", "".starts_with(|c: char| true));
    println!("{}", "".ends_with(|c: char| true));
    println!("{}", "".contains(|c: char| true));
    let wide = "é ü 漢";
    println!("{}", wide.starts_with(|c: char| c == 'é'));
    println!("{}", wide.ends_with(|c: char| c == '漢'));
    let needle = 'ü';
    println!("{}", wide.contains(|c: char| c == needle));
    println!("{}", "aaé".ends_with(|c: char| c == 'é'));
    println!("{}", wide.contains(|c: char| c.is_ascii()));
}
