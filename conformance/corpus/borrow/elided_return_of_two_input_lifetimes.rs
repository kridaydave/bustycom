// kind = "error"
// code = "E0106"
//
// Two `&` parameters, an elided return. rustc's elision rule assigns the elided
// output lifetime only when the input list writes **exactly one** lifetime position,
// and a `&str` parameter is one position and a `&'a str` parameter is another —
// whatever names they share. With two there is no single candidate, so the return
// must write its lifetime and rustc answers `E0106`.
//
// This build counted a lifetime's *presence* rather than the number of positions: a
// parameter that could supply the returned pointee made the return "sourced", and
// this program compiled and printed `a`. That is the silent direction — the caller
// was handed a reference nothing tied to one argument — and the two `&mut` corpus row
// beside it is the other half of the rule.
// ---
fn pick<'a>(x: &'a str, y: &str) -> &str {
    x
}

fn main() {
    println!("{}", pick("a", "b"));
}
