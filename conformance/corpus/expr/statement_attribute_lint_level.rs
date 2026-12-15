// kind = "pass"
// stdout = "1 2 3 4 5\n"
// exit = 0
//
// A lint level on a statement is inert: `allow`, `warn`, `deny`, `forbid` and `expect`
// say how loudly a diagnostic is reported, and a diagnostic is not part of what a
// program runs. rustc builds this program and prints `1 2 3 4 5`, and so does this
// build, with the attributes dropped.
//
// Every binding is read back afterwards, so a build that dropped the *statement*
// instead of the attribute fails on the name rather than printing something shorter.
// The other direction — an attribute that is not a lint level, refused by its own name
// — is `statement_attribute_repr_refused.rs` and
// `statement_attribute_unknown_refused.rs`.
// ---
fn main() {
    #[allow(unused_mut)]
    let mut p = 1u32;
    #[warn(unused)]
    let w = 2u32;
    #[deny(unused)]
    let d = 3u32;
    #[forbid(unused)]
    let f = 4u32;
    #[expect(unused)]
    let e = 5u32;
    println!("{} {} {} {} {}", p, w, d, f, e);
}
