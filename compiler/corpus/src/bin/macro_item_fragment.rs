// The `item` fragment specifier matches a whole item and hands it back: here a
// braced `struct` and a `macro_rules!` definition carrying its own arms. A macro
// that forwards a definition — `anyhow`'s `__ensure!` — is this shape.
//
// A bare `fn` item is not covered yet: `parse_file` strips function bodies before
// it parses, so a `fn` passed through a fragment arrives with an empty body. That
// is a separate, pre-existing limit of the body-stripping pass, not of the
// fragment, and it is why this program forwards items that carry no `fn` body.
macro_rules! keep { ($item:item) => { $item } }
keep!(struct S { v: i64 });
keep!(macro_rules! three { () => { 3 } });
pub fn main() {
    let s = S { v: 4 };
    println!("{}", s.v + three!());
}
