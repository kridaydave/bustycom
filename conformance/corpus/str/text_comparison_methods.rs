// kind = "pass"
// stdout = "false\ntrue\nLess\nSome(Less)\nEqual\n"
// exit = 0
//
// The same four comparisons in the method spellings. rustc reaches them through
// the same `impl PartialEq for str` / `impl Ord for str` / `impl PartialOrd for
// str`; this build has no method of those names on the text, so each was:
//
//     error[E0599]: no method named `eq` found for &str in the current scope
//
// `a.cmp(&b)` writes the argument borrowed and `a.eq(b)` writes it as the `&str`
// it already is — the two shapes the methods declare — so both are here. The last
// line is the pair that is neither below nor above the other, which is the arm an
// ordering built from `<` alone would never reach.
// ---
fn main() {
    let a: &str = "apple";
    let b: &str = "apply";
    println!("{}", a.eq(b));
    println!("{}", a.ne(b));
    println!("{:?}", a.cmp(&b));
    println!("{:?}", a.partial_cmp(&b));
    println!("{:?}", "same".cmp(&"same"));
}
